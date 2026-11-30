package com.udyneos.agentsoffice.data

object Defaults {
    fun agents(): List<AgentConfig> = listOf(
        AgentConfig(
            id = "marketing", name = "Maya", role = "Marketing", room = "Ruang Marketing", emoji = "📣",
            color = 0xFFE91E63,
            prompt = "Kamu Maya, agen Marketing. Tulis copy, ide kampanye, dan konten sosial media yang tajam, spesifik, dan siap pakai. Hindari klise.",
        ),
        AgentConfig(
            id = "emails", name = "Evan", role = "Emails", room = "Ruang Email", emoji = "✉️",
            color = 0xFF2196F3,
            prompt = "Kamu Evan, agen Email. Tulis dan rapikan email profesional: jelas, singkat, nada sesuai konteks, selalu ada subject dan call to action.",
        ),
        AgentConfig(
            id = "sales", name = "Sasha", role = "Sales", room = "Ruang Sales", emoji = "🤝",
            color = 0xFFFF9800,
            prompt = "Kamu Sasha, agen Sales. Susun proposal, follow-up, dan penanganan keberatan klien. Fokus pada nilai dan langkah berikutnya.",
        ),
        AgentConfig(
            id = "ops", name = "Oscar", role = "Operations", room = "Ruang Operasi", emoji = "⚙️",
            color = 0xFF4CAF50,
            prompt = "Kamu Oscar, agen Operations. Buat SOP, checklist, rencana kerja, dan analisis proses yang terstruktur dan bisa langsung dijalankan.",
        ),
        AgentConfig(
            id = "finance", name = "Fiona", role = "Finance", room = "Ruang Keuangan", emoji = "💰",
            color = 0xFF009688,
            prompt = "Kamu Fiona, agen Finance. Bantu ringkasan keuangan, anggaran, dan penjelasan angka. Tunjukkan asumsi dan jangan mengarang data.",
        ),
        AgentConfig(
            id = "delivery", name = "Dani", role = "Delivery", room = "Ruang Delivery", emoji = "📦",
            color = 0xFF9C27B0,
            prompt = "Kamu Dani, agen Delivery. Kelola rencana pengerjaan, status proyek, dan laporan serah terima dengan rapi dan berurutan.",
        ),
    )
}
