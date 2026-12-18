package com.mediadownloader.ytdlp

import android.app.Activity
import android.content.Intent
import android.webkit.WebView
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout
import java.util.UUID

@InvokeArg
class FetchMetadataArgs {
    lateinit var url: String
}

@InvokeArg
class DownloadItemArgs {
    lateinit var id: String
    lateinit var url: String
    var title: String = ""
    var mode: String = "video"
    var bestQuality: Boolean = true
    var videoResolution: String = "2160"
    var videoContainer: String = "mp4"
    var audioFormat: String = "mp3"
}

@InvokeArg
class CancelItemArgs {
    lateinit var id: String
}

@TauriPlugin
class YtDlpPlugin(private val activity: Activity) : Plugin(activity) {

    private val pluginScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun load(webView: WebView) {
        super.load(webView)

        // Wire ForegroundService progress events back to Tauri frontend
        DownloadForegroundService.progressListener = { event ->
            val payload = JSObject().apply {
                put("id", event.id)
                put("status", event.status)
                put("progress", event.progress)
                put("speedText", event.speedText)
                put("etaText", event.etaText)
                put("fileSizeText", event.fileSizeText)
                event.errorMessage?.let { put("errorMessage", it) }
                event.outputPath?.let { put("outputPath", it) }
            }
            trigger("download-progress", payload)
        }

        // Initialize YoutubeDL and FFmpeg asynchronously on startup
        pluginScope.launch {
            try {
                val appContext = activity.applicationContext
                YoutubeDL.getInstance().init(appContext)
                FFmpeg.getInstance().init(appContext)
                initDeferred.complete(Unit)
            } catch (err: Exception) {
                initDeferred.completeExceptionally(err)
            }
        }

        // Handle cold-start Android Share Sheet intent
        handleShareIntent(activity.intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleShareIntent(intent)
    }

    private fun handleShareIntent(intent: Intent?) {
        if (intent?.action != Intent.ACTION_SEND) return
        if (intent.type != "text/plain") return

        val sharedText = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
        if (sharedText.isEmpty()) return

        val urlMatch = Regex("https?://\\S+").find(sharedText)?.value ?: sharedText
        val payload = JSObject().apply {
            put("url", urlMatch)
        }
        trigger("shared-url-received", payload)
    }

    @Command
    fun fetchMetadata(invoke: Invoke) {
        val args = invoke.parseArgs(FetchMetadataArgs::class.java)
        pluginScope.launch {
            try {
                awaitInitialized()
                val info = withTimeout(15_000L) {
                    YoutubeDL.getInstance().getInfo(args.url)
                }

                val result = JSObject().apply {
                    put("id", UUID.randomUUID().toString())
                    put("url", args.url)
                    put("title", info.title ?: args.url)
                    put("channel", info.uploader ?: info.channel ?: "Unknown channel")
                    put("durationSec", info.duration.coerceAtLeast(0))
                    put("thumbnailUrl", info.thumbnail ?: "")
                }
                invoke.resolve(result)
            } catch (err: kotlinx.coroutines.TimeoutCancellationException) {
                invoke.reject("Metadata fetch timed out")
            } catch (err: Exception) {
                invoke.reject(err.message ?: "Metadata fetch failed")
            }
        }
    }

    @Command
    fun downloadItem(invoke: Invoke) {
        val args = invoke.parseArgs(DownloadItemArgs::class.java)
        val spec = DownloadTaskSpec(
            id = args.id,
            url = args.url,
            title = args.title,
            mode = args.mode,
            bestQuality = args.bestQuality,
            videoResolution = args.videoResolution,
            videoContainer = args.videoContainer,
            audioFormat = args.audioFormat
        )
        DownloadForegroundService.enqueue(activity.applicationContext, spec)
        invoke.resolve(JSObject())
    }

    @Command
    fun cancelItem(invoke: Invoke) {
        val args = invoke.parseArgs(CancelItemArgs::class.java)
        DownloadForegroundService.cancelItem(args.id)
        invoke.resolve(JSObject())
    }

    @Command
    fun cancelAll(invoke: Invoke) {
        DownloadForegroundService.cancelAll()
        invoke.resolve(JSObject())
    }

    companion object {
        private val initDeferred = CompletableDeferred<Unit>()

        suspend fun awaitInitialized() {
            initDeferred.await()
        }
    }
}
