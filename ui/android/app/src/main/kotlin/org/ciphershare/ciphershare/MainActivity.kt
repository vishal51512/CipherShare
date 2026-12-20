package org.ciphershare.ciphershare

import android.content.Context
import android.os.Bundle
import io.flutter.embedding.android.FlutterActivity

class MainActivity : FlutterActivity() {
    private external fun initializeStore(app: Context, path: String)
    override fun onCreate(savedInstanceState: Bundle?) {
        System.loadLibrary("ciphershare")
        initializeStore(applicationContext, noBackupFilesDir.absolutePath)
        super.onCreate(savedInstanceState)
    }
}
