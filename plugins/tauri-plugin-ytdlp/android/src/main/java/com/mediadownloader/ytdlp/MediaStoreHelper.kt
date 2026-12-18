package com.mediadownloader.ytdlp

import android.content.ContentValues
import android.content.Context
import android.media.MediaScannerConnection
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream

object MediaStoreHelper {
    private const val APP_FOLDER_NAME = "MediaDownloader"

    fun mimeTypeForFile(file: File, isAudio: Boolean): String {
        return when (file.extension.lowercase()) {
            "mp4" -> "video/mp4"
            "mkv" -> "video/x-matroska"
            "webm" -> if (isAudio) "audio/webm" else "video/webm"
            "m4a" -> "audio/mp4"
            "mp3" -> "audio/mpeg"
            "opus" -> "audio/opus"
            else -> if (isAudio) "audio/*" else "video/*"
        }
    }

    /**
     * Copies a completed media file from private app cache into public Movies/ or Music/
     * via MediaStore so it appears immediately in Gallery and Music apps without
     * requiring MANAGE_EXTERNAL_STORAGE, then deletes the source cache file.
     */
    fun publishAndDeleteCacheFile(
        context: Context,
        cacheFile: File,
        isAudio: Boolean
    ): String {
        val mimeType = mimeTypeForFile(cacheFile, isAudio)

        val publishedPath = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            publishViaMediaStoreApi29(context, cacheFile, mimeType, isAudio)
        } else {
            publishLegacyPublicDir(context, cacheFile, mimeType, isAudio)
        }

        cacheFile.delete()
        return publishedPath
    }

    private fun publishViaMediaStoreApi29(
        context: Context,
        sourceFile: File,
        mimeType: String,
        isAudio: Boolean
    ): String {
        val resolver = context.contentResolver
        val baseDir = if (isAudio) Environment.DIRECTORY_MUSIC else Environment.DIRECTORY_MOVIES
        val relativePath = "$baseDir/$APP_FOLDER_NAME"
        val collection = if (isAudio) {
            MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        } else {
            MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        }

        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, sourceFile.name)
            put(MediaStore.MediaColumns.MIME_TYPE, mimeType)
            put(MediaStore.MediaColumns.RELATIVE_PATH, relativePath)
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }

        val uri = resolver.insert(collection, values)
            ?: throw IllegalStateException("MediaStore insert returned null for ${sourceFile.name}")

        try {
            resolver.openOutputStream(uri)?.use { outStream ->
                FileInputStream(sourceFile).use { inStream ->
                    inStream.copyTo(outStream, bufferSize = 64 * 1024)
                }
            } ?: throw IllegalStateException("Failed to open MediaStore output stream")

            val finalizeValues = ContentValues().apply {
                put(MediaStore.MediaColumns.IS_PENDING, 0)
            }
            resolver.update(uri, finalizeValues, null, null)
            return "$relativePath/${sourceFile.name}"
        } catch (err: Exception) {
            resolver.delete(uri, null, null)
            throw err
        }
    }

    @Suppress("DEPRECATION")
    private fun publishLegacyPublicDir(
        context: Context,
        sourceFile: File,
        mimeType: String,
        isAudio: Boolean
    ): String {
        val rootType = if (isAudio) Environment.DIRECTORY_MUSIC else Environment.DIRECTORY_MOVIES
        val publicRoot = Environment.getExternalStoragePublicDirectory(rootType)
        val targetDir = File(publicRoot, APP_FOLDER_NAME).apply { mkdirs() }
        val targetFile = File(targetDir, sourceFile.name)

        FileInputStream(sourceFile).use { input ->
            FileOutputStream(targetFile).use { output ->
                input.copyTo(output, bufferSize = 64 * 1024)
            }
        }

        MediaScannerConnection.scanFile(
            context,
            arrayOf(targetFile.absolutePath),
            arrayOf(mimeType),
            null
        )

        return targetFile.absolutePath
    }
}
