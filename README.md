# CraftDrop

**CraftDrop**, PDF ve diğer dosyaları **e-posta göndermeden** doğrudan **MailCraft** klasörlerine (POP, IMAP, JMAP, Exchange ve yerel `.mailcraft` arşivleri) aktarmanızı sağlayan, Rust ile yazılmış hafif ve çapraz platform (macOS & Windows) bir sağ tık aracıdır.

Klasik Outlook'taki *"dosyayı doğrudan klasöre sürükle-bırak"* deneyimini MailCraft'a getirir.

## Özellikler

- **Otomatik Protokol Algılama:** MailCraft hesaplarınızı (`POP`, `IMAP`, `JMAP`, `Exchange`, `Yerel`) otomatik algılar ve protokol etiketleriyle listeler.
  - **POP / Yerel:** Dosyayı doğrudan yerel MailCraft klasörüne ekler.
  - **IMAP / JMAP / Exchange:** Dosyayı klasöre ekler ve sunucu eşitlemesi için sıraya alır.
- **Çoklu Dosya Desteği:** Tek seferde birden fazla PDF/dosya seçip:
  - **Ayrı kayıtlar** olarak (her dosya kendi adıyla ayrı bir öğe), veya
  - **Tek kayıt** altında (özel başlık + tüm dosyalar ek olarak) aktarabilirsiniz.
- **Anlık Klasör Arama:** Yerel Rust GUI (`egui`/`eframe`) üzerinden klasör, hesap veya protokol adına (`POP`, `IMAP`) göre anında filtreleme; son kullanılan klasörü hatırlar.
- **Sağ Tık Entegrasyonu (Tek Komutla Kurulum):**
  - **macOS:** Finder **Sağ Tık › Hızlı İşlemler › CraftDrop — MailCraft Klasörüne Aktar**
  - **Windows:** Explorer **Sağ Tık › Gönder (Send to) › CraftDrop (MailCraft)** (çoklu dosya) ve **Sağ Tık › CraftDrop** (tek dosya, yönetici izni gerektirmez).
- **Tam UTF-8 / Türkçe Karakter Desteği:** RFC 2047 / RFC 5987 ve macOS NFC normalizasyonu ile Türkçe dosya adları bozulmadan aktarılır.
- **Headless CLI Modu:** Script ve otomasyonlar için doğrudan komut satırından kullanılabilir.

## Ön Koşul

1. [MailCraft](https://mailcraft.dev/) ve `mailcraft-cli` kurulu olmalıdır.
2. MailCraft içinde şu iznin açık olması gerekir (bir kez):
   > **File › Options › AI agents › Let AI agents use MailCraft**

## Kurulum (Kaynak Koddan)

```bash
cargo build --release
./target/release/craftdrop install
```

Kaldırmak için:

```bash
craftdrop uninstall
```

## Kullanım

### 1. Sağ Tık Menüsü (macOS & Windows)
- **macOS:** Finder'da 1 veya daha fazla dosya seçin → **Sağ Tık › Hızlı İşlemler › CraftDrop — MailCraft Klasörüne Aktar**.
- **Windows:** Explorer'da 1 veya daha fazla dosya seçin → **Sağ Tık › Gönder (Send to) › CraftDrop (MailCraft)**.

### 2. Komut Satırı (CLI)
```bash
# Arayüzü (klasör seçiciyi) açarak aktar
craftdrop fatura1.pdf fatura2.pdf

# Hesapları ve klasörleri protokolleriyle listele
craftdrop accounts

# Arayüz açmadan doğrudan hedef klasöre aktar
craftdrop --account "hesap@ornek.com" --folder "Faturalar" fatura1.pdf fatura2.pdf

# Birden fazla dosyayı tek kayıt içinde topla
craftdrop --account "hesap@ornek.com" --folder "Faturalar" --combined --subject "Ocak Evrakları" *.pdf
```

## Lisans

[MIT](LICENSE)
