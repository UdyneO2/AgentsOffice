# Setup Google (untuk /google-workspace dan "Ke Docs")

Aplikasi memakai Google Identity Authorization API dengan scope `drive.file`. Tidak ada client secret di kode;
Google mencocokkan aplikasi lewat **package name + SHA-1 tanda tangan**.

1. Buka Google Cloud Console, buat atau pilih project.
2. APIs & Services > Library > aktifkan **Google Drive API**.
3. APIs & Services > OAuth consent screen: isi data aplikasi, tambahkan akun Anda sebagai **test user**
   (selama status Testing, hanya test user yang bisa memberi izin).
4. APIs & Services > Credentials > Create credentials > **OAuth client ID** > tipe **Android**:
   - Package name: `com.udyneos.agentsoffice`
   - SHA-1: dari keystore yang dipakai build Anda.
     Debug lokal: `keytool -list -v -keystore ~/.android/debug.keystore -alias androiddebugkey -storepass android`
5. Buat satu client per keystore (debug lokal, debug GitHub Actions, rilis) bila SHA-1-nya berbeda.
6. Di aplikasi: Settings > **Tes koneksi Google**, setujui layar izin.

Catatan: access token berlaku sekitar 1 jam dan diminta ulang otomatis setiap ekspor (tanpa layar izin lagi
setelah disetujui sekali).
