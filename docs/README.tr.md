<div align="center">

<img src="../assets/logo-512.png" width="128" alt="Oxitune logosu">

# Oxitune

**Rust ile yazılmış, hızlı ve kullanımı kolay bir müzik çalar.**

Kendi dosyalarınız ya da kendi [Jellyfin](https://jellyfin.org) sunucunuz, sade, siyah bir arayüz, senkron şarkı sözleri, albüm kapakları ve tek tıkla kurulum.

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
- **Kitaplık ve çalma listeleri.** Listelere, albümlere, şarkılara ya da türlere göre gezin; arama büyük/küçük harf ve Türkçe karakterlerden bağımsızdır. Listeleri birkaç tıklamayla oluşturun, adlandırın, sıralayın ve doldurun.
- **Her pencereye sığar.** Büyük ekranda geniş, pencereyi daraltınca telefon uygulaması kadar derli toplu.
- **Kendi Jellyfin sunucunuz.** Giriş yapın; sunucudaki kitaplık ve çalma listeleri, bu bilgisayardan eklediğiniz klasörlerle birlikte görünür. Listelerde yaptığınız değişiklikler sunucuya kaydedilir, diğer cihazlarınızda da görünür. Şarkılar çalınmadan önce indirilir, sıradaki önceden hazırlanır.
- **İndirmeler.** Bir listeyi, albümü ya da türü bilgisayarınızda tutun: özgün dosya olarak ya da daha az yer kaplayan 96, 128 veya 192 kbps kalitede.
- **Çok sayıda biçim.** MP3, FLAC, OGG, WAV, AAC/M4A ve daha fazlası.
- **Senkron şarkı sözleri.** `.lrc` dosyaları ve gömülü sözler okunur; eksik olanlar [lrclib.net](https://lrclib.net)'ten bulunabilir.
- **İnternetten künye.** Eksik başlık, sanatçı, albüm ve kapak bulunur, sanatçı biyografisi gösterilir; düzeltilen etiketler dosyalara yazılabilir (ikisi de isteğe bağlı; sunucuya ait dosyalar hiç değiştirilmez).
- **10 bantlı ekolayzır** ve **spektrum / dalga formu görselleştirici**.
- **Windows entegrasyonu.** Medya tuşları, Windows medya kartı ve görev çubuğu önizlemesinde Önceki / Oynat / Sonraki düğmeleri.
- **Başka görünümler.** Varsayılan *Oxitune* görünümünün yanında, *Ayarlar → Görünüm*'de *Modern* (koyu ve açık) ve *Klasik*.
- **Türkçe ve English.**
- **Güncellemeler GitHub'dan.** *Ayarlar → Güncellemeleri denetle* yeni kurucuyu indirir, SHA-256 sağlama toplamını doğrular ve kurar.
- **Taşınabilir veri.** Ayarlar, listeler ve kütüphane program yanındaki `oxitune-data` klasöründe durur.

## Jellyfin'e bağlanma

1. Oxitune'u açıp kullanıcı adınızı ve parolanızı yazın.
2. Sunucu bu bilgisayarda değilse **Sunucu adresi**'ne tıklayıp adresi girin (örneğin `https://muzik.example.com`).
3. **Giriş Yap**'a basın.

Sunucunuz yoksa **Sunucusuz kullan**'a tıklayın ve *Ayarlar*'dan bir müzik klasörü ekleyin.

Parola bir kez kullanılır, saklanmaz. Jellyfin'in verdiği erişim anahtarı Windows hesabınızla şifrelenir.
Kütüphane açılışta ve iki dakikada bir eşitlenir. Sunucu aynı bilgisayardaysa şarkılar doğrudan klasöründen
çalınır, kopyalanmaz.

Ayarlardaki *Şarkı yükle*, Jellyfin sunucusunun yanında çalışan küçük bir ek hizmet ister. Bu hizmet henüz
bu depoda değil; geri kalan her şey standart bir Jellyfin sunucusuyla çalışır.

## Klavye kısayolları

| Tuşlar | İşlev |
| --- | --- |
| `Boşluk` | Oynat / duraklat |
| `Ctrl` + `→` / `←` | Sonraki / önceki şarkı |
| `Ctrl` + `↑` / `↓` | Ses aç / kıs |
| `Ctrl` + `F` | Ara |
| `Esc` | Geri dön |
| `Enter` / `Delete` | Seçili şarkıyı çal / listeden çıkar (*Modern* ve *Klasik* görünümler) |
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
