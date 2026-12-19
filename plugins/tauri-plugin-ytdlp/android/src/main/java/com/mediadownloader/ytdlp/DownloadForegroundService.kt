package com.mediadownloader.ytdlp

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger

data class DownloadTaskSpec(
    val id: String,
    val url: String,
    val title: String,
    val mode: String,
    val bestQuality: Boolean,
    val videoResolution: String,
    val videoContainer: String,
    val audioFormat: String
)

data class ProgressEvent(
    val id: String,
    val status: String,
    val progress: Double,
    val speedText: String = "",
    val etaText: String = "",
    val fileSizeText: String = "",
    val errorMessage: String? = null,
    val outputPath: String? = null
)

class DownloadForegroundService : Service() {

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var wakeLock: PowerManager.WakeLock? = null
    private val activeCount = AtomicInteger(0)

    override fun onCreate() {
        super.onCreate()
        createNotificationChannel()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val taskId = intent?.getStringExtra(EXTRA_TASK_ID) ?: return START_NOT_STICKY
        val spec = pendingTasks.remove(taskId) ?: return START_NOT_STICKY

        val initialNotification = buildNotification(
            title = spec.title.ifBlank { "Preparing download" },
            stage = "Downloading",
            percent = 0
        )

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIFICATION_ID,
                initialNotification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            )
        } else {
            startForeground(NOTIFICATION_ID, initialNotification)
        }

        acquireWakeLock()
        activeCount.incrementAndGet()
        activeIds.add(spec.id)

        serviceScope.launch {
            try {
                executeDownload(spec)
            } finally {
                activeIds.remove(spec.id)
                if (activeCount.decrementAndGet() <= 0) {
                    releaseWakeLock()
                    stopForeground(STOP_FOREGROUND_REMOVE)
                    stopSelf()
                }
            }
        }

        return START_NOT_STICKY
    }

    override fun onDestroy() {
        releaseWakeLock()
        serviceScope.cancel()
        super.onDestroy()
    }

    private suspend fun executeDownload(spec: DownloadTaskSpec) {
        val isAudio = spec.mode == "audio"
        val workDir = File(cacheDir, "ytdlp/${spec.id}").apply {
            deleteRecursively()
            mkdirs()
        }

        val initialStatus = if (isAudio) "downloading_audio" else "downloading_video"
        emitProgress(ProgressEvent(id = spec.id, status = initialStatus, progress = 0.0))

        try {
            YtDlpPlugin.awaitInitialized()

            val request = YoutubeDLRequest(spec.url).apply {
                if (isAudio) {
                    addOption("-f", "bestaudio/best")
                    addOption("-x")
                    addOption("--audio-format", spec.audioFormat)
                    addOption("--audio-quality", "0")
                    addOption("--embed-thumbnail")
                    addOption("--convert-thumbnails", "jpg")
                    addOption("--add-metadata")
                    addOption("--no-embed-info-json")
                    addOption("--parse-metadata", "%(artist,creator,uploader,channel)s:%(meta_artist)s")
                    addOption("--parse-metadata", "%(track,title)s:%(meta_title)s")
                    addOption("--parse-metadata", "%(album,track,title)s:%(meta_album)s")
                    addOption("--parse-metadata", "title:(?P<meta_artist>.+?)\\s*[-–—]\\s*(?P<meta_title>.+)")
                    addOption("--replace-in-metadata", "meta_artist,artist")
                    addOption("\\s*[-–—]\\s*Topic\\s*$")
                    addOption("")
                    addOption("--replace-in-metadata", "meta_artist,artist")
                    addOption("(?i)\\s*VEVO\\s*$")
                    addOption("")
                    addOption(
                        "--postprocessor-args",
                        "ThumbnailsConvertor+ffmpeg_o:-vf \"crop='min(iw,ih)':'min(iw,ih)'\""
                    )
                    if (spec.audioFormat.equals("mp3", ignoreCase = true)) {
                        addOption(
                            "--postprocessor-args",
                            "EmbedThumbnail+ffmpeg_o:-id3v2_version 3"
                        )
                    }
                } else {
                    val isMp4 = spec.videoContainer.equals("mp4", ignoreCase = true)
                    val formatExpr = when {
                        isMp4 && spec.bestQuality ->
                            "bestvideo+bestaudio[ext=m4a]/bestvideo+bestaudio/best"
                        isMp4 && !spec.bestQuality ->
                            "bestvideo[height<=${spec.videoResolution}]+bestaudio[ext=m4a]/bestvideo[height<=${spec.videoResolution}]+bestaudio/best[height<=${spec.videoResolution}]"
                        !isMp4 && spec.bestQuality ->
                            "bestvideo+bestaudio/best"
                        else ->
                            "bestvideo[height<=${spec.videoResolution}]+bestaudio/best[height<=${spec.videoResolution}]"
                    }
                    addOption("-f", formatExpr)
                    addOption("--merge-output-format", spec.videoContainer)
                    if (isMp4) {
                        addOption(
                            "--postprocessor-args",
                            "Merger+ffmpeg_o:-c:v copy -c:a aac -b:a 192k -movflags +faststart"
                        )
                    }
                }

                addOption("--no-playlist")
                addOption("--newline")
                addOption("-o", File(workDir, "%(title)s.%(ext)s").absolutePath)
            }

            var currentStatus = initialStatus
            var destinationHits = 0
            var lastEmitMs = 0L

            YoutubeDL.getInstance().execute(request, spec.id) { progress, etaInSeconds, line ->
                if (cancelledIds.contains(spec.id)) return@execute

                val trimmed = line?.trim().orEmpty()
                var statusChanged = false

                if (trimmed.startsWith("[download] Destination:")) {
                    destinationHits += 1
                    val next = if (!isAudio && destinationHits >= 2) {
                        "downloading_audio"
                    } else if (!isAudio) {
                        "downloading_video"
                    } else {
                        "downloading_audio"
                    }
                    if (next != currentStatus) {
                        currentStatus = next
                        statusChanged = true
                    }
                } else if (
                    trimmed.startsWith("[Merger]") ||
                    trimmed.startsWith("[ExtractAudio]") ||
                    trimmed.startsWith("[EmbedThumbnail]") ||
                    trimmed.startsWith("[Metadata]")
                ) {
                    if (currentStatus != "merging") {
                        currentStatus = "merging"
                        statusChanged = true
                    }
                }

                val now = System.currentTimeMillis()
                val clampedPct = progress.toDouble().coerceIn(0.0, 100.0)
                if (statusChanged || now - lastEmitMs >= 100L || clampedPct >= 100.0) {
                    lastEmitMs = now
                    val etaText = if (etaInSeconds > 0) formatEta(etaInSeconds) else ""
                    val stageLabel = if (currentStatus == "merging") "Merging" else "Downloading"

                    updateNotification(
                        title = spec.title,
                        stage = stageLabel,
                        percent = clampedPct.toInt()
                    )

                    emitProgress(
                        ProgressEvent(
                            id = spec.id,
                            status = currentStatus,
                            progress = if (currentStatus == "merging") 100.0 else clampedPct,
                            etaText = etaText
                        )
                    )
                }
            }

            if (cancelledIds.remove(spec.id)) {
                workDir.deleteRecursively()
                emitProgress(ProgressEvent(id = spec.id, status = "cancelled", progress = 0.0))
                return
            }

            // Locate the final merged file in workDir and move it to public MediaStore
            val finalFile = workDir.listFiles()
                ?.filter { file ->
                    file.isFile &&
                        !file.name.endsWith(".part") &&
                        !file.name.endsWith(".ytdl") &&
                        !file.name.endsWith(".webp") &&
                        !file.name.endsWith(".jpg")
                }
                ?.maxByOrNull { it.length() }
                ?: throw IllegalStateException("Merged output file not found in cache")

            val publishedPath = MediaStoreHelper.publishAndDeleteCacheFile(
                context = applicationContext,
                cacheFile = finalFile,
                isAudio = isAudio
            )
            workDir.deleteRecursively()

            emitProgress(
                ProgressEvent(
                    id = spec.id,
                    status = "done",
                    progress = 100.0,
                    outputPath = publishedPath
                )
            )
        } catch (err: Exception) {
            workDir.deleteRecursively()
            if (cancelledIds.remove(spec.id)) {
                emitProgress(ProgressEvent(id = spec.id, status = "cancelled", progress = 0.0))
            } else {
                emitProgress(
                    ProgressEvent(
                        id = spec.id,
                        status = "error",
                        progress = 0.0,
                        errorMessage = err.message ?: "Download failed"
                    )
                )
            }
        }
    }

    private fun acquireWakeLock() {
        if (wakeLock?.isHeld == true) return
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        wakeLock = pm.newWakeLock(
            PowerManager.PARTIAL_WAKE_LOCK,
            "MediaDownloader::FFmpegMergeWakeLock"
        ).apply {
            setReferenceCounted(false)
            acquire(60 * 60 * 1000L) // 1 hour safety cap
        }
    }

    private fun releaseWakeLock() {
        wakeLock?.let {
            if (it.isHeld) it.release()
        }
        wakeLock = null
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Media Downloads",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Active media downloads and FFmpeg merges"
            }
            val manager = getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(title: String, stage: String, percent: Int): Notification {
        val indeterminate = stage == "Merging"
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle(title)
            .setContentText("$stage • $percent%")
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setProgress(100, percent, indeterminate)
            .build()
    }

    private fun updateNotification(title: String, stage: String, percent: Int) {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        manager.notify(NOTIFICATION_ID, buildNotification(title, stage, percent))
    }

    private fun formatEta(seconds: Long): String {
        val hrs = seconds / 3600
        val mins = (seconds % 3600) / 60
        val secs = seconds % 60
        return if (hrs > 0) {
            String.format("%d:%02d:%02d", hrs, mins, secs)
        } else {
            String.format("%02d:%02d", mins, secs)
        }
    }

    companion object {
        private const val CHANNEL_ID = "media_downloader_transfers"
        private const val NOTIFICATION_ID = 4102
        private const val EXTRA_TASK_ID = "extra_task_id"

        private val pendingTasks = ConcurrentHashMap<String, DownloadTaskSpec>()
        private val activeIds = ConcurrentHashMap.newKeySet<String>()
        private val cancelledIds = ConcurrentHashMap.newKeySet<String>()

        @Volatile
        var progressListener: ((ProgressEvent) -> Unit)? = null

        private fun emitProgress(event: ProgressEvent) {
            progressListener?.invoke(event)
        }

        fun enqueue(context: Context, spec: DownloadTaskSpec) {
            cancelledIds.remove(spec.id)
            pendingTasks[spec.id] = spec
            val intent = Intent(context, DownloadForegroundService::class.java).apply {
                putExtra(EXTRA_TASK_ID, spec.id)
            }
            ContextCompat.startForegroundService(context, intent)
        }

        fun cancelItem(id: String) {
            cancelledIds.add(id)
            pendingTasks.remove(id)
            YoutubeDL.getInstance().destroyProcessById(id)
        }

        fun cancelAll() {
            pendingTasks.clear()
            for (id in activeIds.toList()) {
                cancelledIds.add(id)
                YoutubeDL.getInstance().destroyProcessById(id)
            }
        }
    }
}
