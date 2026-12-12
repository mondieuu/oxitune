<div align="center">

<img src="../assets/logo-512.png" width="128" alt="Oxitune logosu">

# Oxitune

**Rust ile yazılmış, hızlı ve kullanımı kolay bir müzik çalar.**

Kendi dosyalarınız ya da kendi [Jellyfin](https://jellyfin.org) sunucunuz, sade ve modern arayüz, senkron şarkı sözleri, albüm kapakları ve tek tıkla kurulum.

[**İndir**](https://github.com/mondieuu/oxitune/releases/latest) · [English](../README.md)

<img src="images/library.png" alt="Oxitune kütüphane görünümü" width="860">

</div>

## Kurulum

1. [Son sürümden](https://github.com/mondieuu/oxitune/releases/latest) **`Oxitune-Setup-x.y.z.exe`** dosyasını indirin.
2. Çalıştırın, isterseniz klasörü değiştirin ve **Kur**'a basın (arayüz dili sisteminize göre seçilir).

Yönetici izni gerekmez. Kurucu Başlat menüsü ve masaüstü kısayolları ekler; program
*Ayarlar → Uygulamalar* listesinden kaldırılabilir.

> Kurucu henüz imzalı değil; Windows SmartScreen ilk çalıştırmada uyarı gösterebilir.
> **Ek bilgi → Yine de çalıştır** deyin. İndirdiğiniz dosyayı sürüm sayfasındaki
> `SHA256SUMS.txt` ile doğrulayabilirsiniz.

## Özellikler

- **Hızlı.** Büyük kütüphanelerde bile akıcı kalan yerel Rust uygulaması; kapaklar arka planda çözülür.
- **Kütüphane ve çalma listeleri.** Klasör ekleyin, sanatçı ve albüme göre gezin, albüme tıklayıp şarkılarını görün ya da *Tüm şarkılar* sekmesini kullanın. Büyük/küçük harf ve Türkçe karakterlerden bağımsız arama.
- **Kendi Jellyfin sunucunuz.** *Dosya → Ayarlar*'dan giriş yapın; sunucudaki kütüphane ve çalma listeleri yerel müziğinizin yanında görünür. Listelerde yaptığınız değişiklikler sunucuya kaydedilir, diğer cihazlarınızda da görünür. Şarkılar çalınmadan önce indirilir, sıradaki önceden hazırlanır.
- **Çok sayıda biçim.** MP3, FLAC, OGG, WAV, AAC/M4A ve daha fazlası.
- **Senkron şarkı sözleri.** `.lrc` dosyaları ve gömülü sözler okunur; eksik olanlar [lrclib.net](https://lrclib.net)'ten bulunabilir.
- **İnternetten künye.** Eksik başlık, sanatçı, albüm ve kapak bulunur, sanatçı biyografisi gösterilir; düzeltilen etiketler dosyalara yazılabilir (ikisi de isteğe bağlı; sunucuya ait dosyalar hiç değiştirilmez).
- **10 bantlı ekolayzır** ve **spektrum / dalga formu görselleştirici**.
- **Windows entegrasyonu.** Medya tuşları, Windows medya kartı ve görev çubuğu önizlemesinde Önceki / Oynat / Sonraki düğmeleri.
- **Temalar.** *Modern* (koyu ve açık; renkler albüm kapağından alınır) ve *Klasik*.
- **Türkçe ve English.**
- **Güncellemeler GitHub'dan.** *Dosya → Ayarlar → Güncellemeleri denetle* yeni kurucuyu indirir, SHA-256 sağlama toplamını doğrular ve kurar.
- **Taşınabilir veri.** Ayarlar, listeler ve kütüphane program yanındaki `oxitune-data` klasöründe durur.

## Jellyfin'e bağlanma

1. *Dosya → Ayarlar → Müzik sunucusu (Jellyfin)* bölümünü açın.
2. Adresi (örneğin `http://localhost:8096`), kullanıcı adınızı ve parolanızı yazıp **Giriş yap**'a basın.

Parola bir kez kullanılır, saklanmaz. Jellyfin'in verdiği erişim anahtarı Windows hesabınızla şifrelenir.
Kütüphane açılışta ve beş dakikada bir eşitlenir. Sunucu aynı bilgisayardaysa şarkılar doğrudan klasöründen
çalınır, kopyalanmaz.

## Klavye kısayolları

| Tuşlar | İşlev |
| --- | --- |
| `Boşluk` | Oynat / duraklat |
| `Ctrl` + `→` / `←` | Sonraki / önceki şarkı |
| `Ctrl` + `↑` / `↓` | Ses aç / kıs |
| `Enter` | Seçili şarkıyı çal |
| `Delete` | Seçili şarkıyı listeden çıkar |
| Medya tuşları | Oynat/duraklat, sonraki, önceki |

## Gizlilik

Oxitune yalnızca siz izin verdiğinizde internete bağlanır: şarkı sözleri (lrclib.net), künye ve kapaklar
(iTunes Search API), biyografiler (Wikipedia) ve güncelleme denetimi (GitHub). Bir Jellyfin sunucusuna giriş yaparsanız o sunucuyla da konuşur. Çevrim içi aramalar
*Ayarlar*'dan kapatılabilir; müzik dosyalarınız bilgisayarınızdan çıkmaz.

## Kaynaktan derleme

[Rust](https://rustup.rs) (stable) kurulu olmalı.

```powershell
git clone https://github.com/mondieuu/oxitune.git
cd oxitune
cargo run --release -p oxitune
cargo test --workspace
./scripts/build-installer.ps1
```

## Lisans

[MIT](../LICENSE)
