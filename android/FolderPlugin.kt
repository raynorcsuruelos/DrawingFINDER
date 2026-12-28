package com.raynor.drawingfinder

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class OpenArgs { lateinit var id: String }

@TauriPlugin
class FolderPlugin(private val activity: Activity) : Plugin(activity) {
    private val prefs = activity.getSharedPreferences("folder", Context.MODE_PRIVATE)

    @Command
    fun choose(invoke: Invoke) {
        startActivityForResult(invoke, Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), "picked")
    }

    @ActivityCallback
    private fun picked(invoke: Invoke, result: ActivityResult) {
        val uri = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || uri == null) {
            invoke.resolve(JSObject().apply { put("cancelled", true) })
            return
        }
        try {
            release()
            activity.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            prefs.edit().putString("uri", uri.toString()).apply()
            scan(invoke)
        } catch (e: Exception) { invoke.reject(e.message ?: "Could not use that folder.") }
    }

    @Command
    fun scan(invoke: Invoke) {
        val saved = prefs.getString("uri", null)
        if (saved == null) { invoke.resolve(JSObject().apply { put("connected", false) }); return }
        Thread {
            try {
                val tree = Uri.parse(saved)
                val rootId = DocumentsContract.getTreeDocumentId(tree)
                val folder = displayName(DocumentsContract.buildDocumentUriUsingTree(tree, rootId)) ?: "Drawings"
                val records = JSArray()
                var skipped = 0
                val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME,
                    Document.COLUMN_MIME_TYPE, Document.COLUMN_LAST_MODIFIED, Document.COLUMN_SIZE)
                val queue = ArrayDeque(listOf(rootId to folder))
                while (queue.isNotEmpty()) {
                    val (dirId, prefix) = queue.removeFirst()
                    try {
                        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, dirId)
                        activity.contentResolver.query(children, columns, null, null, null)!!.use { c ->
                            while (c.moveToNext()) {
                                val docId = c.getString(0)
                                val name = c.getString(1) ?: continue
                                val path = "$prefix/$name"
                                if (c.getString(2) == Document.MIME_TYPE_DIR) queue.add(docId to path)
                                else if (name.endsWith(".pdf", ignoreCase = true)) records.put(JSObject().apply {
                                    put("id", DocumentsContract.buildDocumentUriUsingTree(tree, docId).toString())
                                    put("name", name)
                                    put("path", path)
                                    put("modified", c.getLong(3))
                                    put("size", c.getLong(4))
                                })
                            }
                        }
                    } catch (e: Exception) {
                        if (dirId == rootId) throw e
                        skipped++
                    }
                }
                invoke.resolve(JSObject().apply {
                    put("folder", folder)
                    put("records", records)
                    put("connected", true)
                    put("warning", if (skipped > 0) "$skipped unreadable folder(s) skipped." else "")
                })
            } catch (e: Exception) { invoke.reject("Folder is unavailable. Choose it again.") }
        }.start()
    }

    @Command
    fun disconnect(invoke: Invoke) {
        release()
        invoke.resolve(JSObject().apply { put("connected", false) })
    }

    @Command
    fun open(invoke: Invoke) {
        val args = invoke.parseArgs(OpenArgs::class.java)
        try {
            activity.startActivity(Intent(Intent.ACTION_VIEW)
                .setDataAndType(Uri.parse(args.id), "application/pdf")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
            invoke.resolve(JSObject())
        } catch (e: Exception) { invoke.reject("No PDF app could open this file.") }
    }

    private fun release() {
        prefs.getString("uri", null)?.let {
            try { activity.contentResolver.releasePersistableUriPermission(Uri.parse(it), Intent.FLAG_GRANT_READ_URI_PERMISSION) }
            catch (_: SecurityException) {}
        }
        prefs.edit().remove("uri").apply()
    }

    private fun displayName(uri: Uri): String? =
        activity.contentResolver.query(uri, arrayOf(Document.COLUMN_DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }
}
