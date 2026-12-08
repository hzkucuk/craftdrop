# CraftDrop (Türkçe)

[![CI](https://github.com/hzkucuk/craftdrop/actions/workflows/ci.yml/badge.svg)](https://github.com/hzkucuk/craftdrop/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

> **🇬🇧 English documentation:** [README.md](README.md)

**CraftDrop**, PDF ve diğer dosyaları **e-posta göndermeden** doğrudan **[MailCraft](https://mailcraft.dev/)** klasörlerine (POP, IMAP, JMAP, Exchange ve yerel `.mailcraft` arşivleri) aktarmanızı sağlayan, Rust ile yazılmış hafif ve çapraz platform (macOS & Windows) bir sağ tık aracıdır.

Klasik Microsoft Outlook'taki *"dosyayı doğrudan klasöre sürükle-bırak"* deneyimini MailCraft'a getirir.

---

## Özellikler

- **Otomatik Protokol Algılama:** MailCraft hesaplarınızı (`POP`, `IMAP`, `JMAP`, `Exchange`, `Yerel`) otomatik algılar ve protokol etiketleriyle listeler:
  - **POP / Yerel:** Dosyayı doğrudan yerel MailCraft klasörüne ekler (tamamen çevrimdışı, mail gönderilmez).
  - **IMAP / JMAP / Exchange:** Dosyayı klasöre ekler ve MailCraft'ın sunucu eşitlemesine verir (mail gönderilmez).
- **Tek Seferde Çoklu Dosya:** Finder veya Windows Explorer'da birden fazla PDF/dosya seçip:
  - **Ayrı kayıtlar** olarak (her dosya kendi adıyla ayrı bir öğe), veya
  - **Tek kayıt** altında (özel başlık + tüm dosyalar ek olarak) aktarabilirsiniz.
- **Hesap & Klasör Ağaç Görünümü (Tree View) + Son Kullanılanlar:** Açılır-kapanır hesap ve alt klasör ağacı, anlık arama, okunaklı Türkçe klasör adları ve son kullanılan **8 klasör yolunu** hatırlayan hızlı seçim bölümü.
- **Menü Çubuğu / Sistem Tepsisi & Açılışta Başlat:** Menü çubuğu simgesi, yerel dosya seçici, pencereye sürükle-bırak, **Açılışta Başlat** ayarı ve dahili log görüntüleyici. Windows'ta tepsi simgesine sol tıklayınca pencere açılır, sağ tıklayınca menü gelir.
- **Sürüklerken Bırakma Alanı (macOS):** Bir dosyayı MailCraft, Thunderbird veya Outlook üzerine sürüklediğinizde imlecin yanında küçük bir bırakma alanı açılır; dosyayı oraya bırakarak MailCraft klasörüne aktarabilir ya da o posta istemcisine verebilirsiniz. Ayarlardan kapatılabilir.
- **Otomatik Güncelleme:** CraftDrop arka planda GitHub Releases'ı kontrol eder; güncellemeyi Ayarlar penceresinden veya menü çubuğundan tek tıkla kurabilirsiniz. macOS'ta indirilen dosya yalnızca beklenen Developer ID ile imzalıysa kabul edilir. Komut satırı: `craftdrop update` (yalnızca kontrol için `--check`).
- **Tek Komutla Sağ Tık Kurulumu:**
  - **macOS:** Finder **Sağ Tık › CraftDrop › hesap › klasör** (üzerine gelince açılan menü) ve **Sağ Tık › Hızlı İşlemler › CraftDrop** (farenin yanında aynı menü).
  - **Windows:** Explorer **Sağ Tık › CraftDrop › hesap › klasör** (çoklu dosya dahil, yönetici izni gerektirmez) ve **Sağ Tık › Gönder (Send to) › CraftDrop (MailCraft)**.
- **Tam Türkçe Karakter Desteği:** RFC 2047 / RFC 5987 ve macOS NFC normalizasyonu sayesinde `ğ, ü, ş, ı, İ, ö, ç` içeren dosya adları bozulmadan aktarılır.
- **Komut Satırı (CLI) Modu:** Script ve toplu arşivleme işleri için arayüz açmadan doğrudan klasöre aktarım.

---

## Hızlı Kurulum

### 1. Ön Koşul (Tek Seferlik Ayar)
1. Bilgisayarınızda **[MailCraft](https://mailcraft.dev/)** ve `mailcraft-cli` kurulu olmalıdır.
2. MailCraft içinde şu izni bir kez açın:
   > **File › Options › AI agents › Let AI agents use MailCraft**

### 2. Hazır Kurulum Paketini İndirin (Önerilen)

En son sürümü **[GitHub Releases](https://github.com/hzkucuk/craftdrop/releases/latest)** sayfasından indirin:

- **macOS (`CraftDrop-*-macos-arm64.dmg`):**
  1. `.dmg` dosyasını açın ve **CraftDrop.app** uygulamasını **Applications (Uygulamalar)** klasörüne sürükleyin.
  2. **CraftDrop**'u açın ve **"Sağ Tık Menüsünü Kur"** butonuna tıklayın.
  *(Not: İlk açılışta macOS uyarısı çıkarsa uygulamaya sağ tıklayıp **Aç** deyin.)*
- **Windows (`CraftDrop-Setup-*-x86_64.exe`):**
  1. Kurulum `.exe` dosyasına çift tıklayın (yönetici izni gerekmez; Türkçe ve İngilizce desteklidir).
  2. Kurulum bittiğinde hem çoklu dosya için **Sağ Tık › Gönder (Send to) › CraftDrop (MailCraft)** hem de tek dosya için sağ tık menüsü otomatik eklenir.

### Alternatif: Kaynak Koddan Derleme
[Rust (cargo)](https://rustup.rs/) kurulu olmalıdır.

#### macOS
```bash
git clone https://github.com/hzkucuk/craftdrop.git
cd craftdrop
cargo build --release
./target/release/craftdrop install
```

#### Windows (PowerShell)
```powershell
git clone https://github.com/hzkucuk/craftdrop.git
cd craftdrop
cargo build --release
.\target\release\craftdrop.exe install
```

Detaylı kurulum adımları ve sorun giderme için: **[docs/INSTALL.md](docs/INSTALL.md)**

---

## Kullanım

### Sağ Tık Menüsü
Menüde en üstte son kullanılan klasörler, altında hesaplar ve klasör ağacı yer alır; bir klasöre tıklamak dosyaları aktarır, küçük bir kart sonucu gösterip kendiliğinden kapanır. **Başka klasör seç…** tam pencereyi açar. Klasör listesi CraftDrop çalışırken 10 dakikada bir ve her aktarımdan sonra yenilenir.

- **macOS:** Finder'da 1 veya daha fazla dosya seçin → **Sağ Tık › CraftDrop**. Finder eklentisi ilk açılışta etkinleşir (Sistem Ayarları › Genel › Giriş Öğeleri ve Uzantılar'dan kapatılabilir).
  - iCloud Drive'a eşitlenen **Masaüstü** ve **Belgeler** klasörlerinde macOS bu menüye izin vermez; orada **Sağ Tık › Hızlı İşlemler › CraftDrop** aynı menüyü farenin yanında açar.
- **Windows:** Explorer'da dosyaları seçin → **Sağ Tık › CraftDrop** (Windows 11'de **Diğer seçenekleri göster** altında). Ayrıca **Sağ Tık › Gönder (Send to) › CraftDrop (MailCraft)** tam pencereyi açar.

### Komut Satırı (CLI)
```bash
# Klasör seçici penceresini açarak aktar
craftdrop fatura1.pdf fatura2.pdf

# Hesap ve klasörleri protokolleriyle listele
craftdrop accounts

# Arayüz açmadan doğrudan hedef klasöre aktar
craftdrop --account "hesap@ornek.com" --folder "Faturalar" fatura1.pdf fatura2.pdf

# Birden fazla dosyayı tek kayıt içinde topla
craftdrop --account "hesap@ornek.com" --folder "Faturalar" --combined --subject "Ocak Evrakları" *.pdf
```

### Kaldırma
```bash
craftdrop uninstall
```

---

## Dokümantasyon

- [Kurulum ve Sorun Giderme Rehberi (EN)](docs/INSTALL.md)
- [Kullanım ve CLI Rehberi (EN)](docs/USAGE.md)
- [English README](README.md)

## Lisans

[MIT](LICENSE)
