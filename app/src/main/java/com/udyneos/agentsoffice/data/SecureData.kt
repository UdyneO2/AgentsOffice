package com.udyneos.agentsoffice.data

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Satu data pribadi (niche, rekening, no WA, dll) yang bisa diminta agen. */
data class DataItem(val id: String, val label: String, val value: String, val note: String = "")

/**
 * Penyimpanan tab Data. Nilai dienkripsi AES-GCM dengan kunci di Android Keystore (kunci tidak bisa diekspor dari perangkat);
 * label dan catatan disimpan biasa agar daftar bisa ditampilkan. Bila kunci hilang (mis. data dipulihkan ke perangkat lain),
 * nilai terbaca kosong dan perlu diisi ulang.
 */
class SecureData(ctx: Context) {
    private val file = File(ctx.filesDir, "data_items.json")

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        if (!ks.containsAlias(ALIAS)) {
            KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
                init(
                    KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                        .setKeySize(256)
                        .build()
                )
            }.generateKey()
        }
        return ks.getKey(ALIAS, null) as SecretKey
    }

    private fun encrypt(plain: String): String {
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.ENCRYPT_MODE, key())
        return Base64.encodeToString(c.iv + c.doFinal(plain.toByteArray(Charsets.UTF_8)), Base64.NO_WRAP)
    }

    private fun decrypt(enc: String): String = runCatching {
        val raw = Base64.decode(enc, Base64.NO_WRAP)
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, raw.copyOfRange(0, 12)))
        String(c.doFinal(raw.copyOfRange(12, raw.size)), Charsets.UTF_8)
    }.getOrDefault("")

    fun load(): List<DataItem> = runCatching {
        if (!file.exists()) return emptyList()
        val arr = JSONArray(file.readText())
        List(arr.length()) {
            val o = arr.getJSONObject(it)
            DataItem(o.getString("id"), o.optString("label"), decrypt(o.optString("value")), o.optString("note"))
        }
    }.getOrElse { emptyList() }

    fun save(items: List<DataItem>) {
        val arr = JSONArray()
        items.forEach {
            arr.put(JSONObject().put("id", it.id).put("label", it.label).put("note", it.note).put("value", encrypt(it.value)))
        }
        file.writeText(arr.toString())
    }

    private companion object { const val ALIAS = "ao_data_key" }
}
