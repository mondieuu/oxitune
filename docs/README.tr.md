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
- **Kitaplık ve çalma listeleri.** Ana sayfada son çalınanlar ve son eklenenler durur. Listelere, albümlere, sanatçılara, şarkılara ya da türlere göre gezin; arama büyük/küçük harf ve Türkçe karakterlerden bağımsızdır. Listeleri birkaç tıklamayla oluşturun, adlandırın, sıralayın ve doldurun.
- **Her pencereye sığar.** Büyük ekranda geniş, pencereyi daraltınca telefon uygulaması kadar derli toplu.
- **Kendi Jellyfin sunucunuz.** Giriş yapın; sunucudaki kitaplık ve çalma listeleri, bu bilgisayardan eklediğiniz klasörlerle birlikte görünür. Listelerde yaptığınız değişiklikler sunucuya kaydedilir, diğer cihazlarınızda da görünür. Şarkılar çalınmadan önce indirilir, sıradaki önceden hazırlanır.
- **İndirmeler.** Bir listeyi, albümü ya da türü bilgisayarınızda tutun: özgün dosya olarak ya da daha az yer kaplayan 96, 128 veya 192 kbps kalitede.
- **Boşluksuz çalma.** Şarkılar arada boşluk olmadan art arda çalar; isterseniz yumuşak geçiş (crossfade) açılır, ReplayGain etiketi olan dosyalarda ses düzeyi dengelenir. Çıkış aygıtı *Ayarlar*'dan seçilir.
- **Kaldığınız yerden devam.** Oxitune'u yeniden açtığınızda son şarkı ve konumu geri gelir.
- **Favoriler ve akıllı listeler.** Şarkıları favorilere ekleyin; *En çok dinlenenler*, *Son çalınanlar* ve *Son eklenenler* kendiliğinden dolar. Jellyfin'de favoriler ve dinlemeler sunucuyla eşitlenir; dinlemeler [ListenBrainz](https://listenbrainz.org)'e de gönderilebilir.
- **Kendi akıllı listeleriniz ve klasörler.** Sanatçı, albüm, ad, tür, yıl, favori ya da çalınma sayısına göre kural koyun, liste kendiliğinden dolsun; çalma listelerini klasörlere ayırın, kendi kapağınızı verin. Kurallar ve klasörler bu bilgisayarda durur.
- **Çevrimdışı da çalışır.** Sunucuya ulaşılamazken yapılan favori ve dinlemeler, bağlantı gelince gönderilir.
- **Paylaşım kartı.** Şarkının ya da sözlerinden en çok altı satırın görselini kopyalayın veya kaydedin.
- **Sıra.** *Sıradaki çal*, *Sıraya ekle* ve yeniden sıralanabilen *Sıradakiler* listesi.
- **Sanatçılar, albümler, diskler.** Sanatçıya göre gezin; çok diskli albümler ve derlemeler bir arada kalır.
- **Kitaplığınız güncel kalır.** Klasörler iki dakikada bir yeni ve silinmiş dosyalar için denetlenir. Kendi dosyalarınızın etiketlerini düzenleyin, M3U listelerini içe ya da dışa aktarın.
- **Şarkı indirme (Vinyra).** Şarkı listesi yazın, TXT dosyası açın ya da YouTube / Spotify liste bağlantısı yapıştırın; [Vinyra](https://github.com/mondieuu/vinyra)'nın indirme çekirdeği her şarkıyı YouTube'da bulur, etiketleri ve kapağıyla MP3, M4A, FLAC ya da WAV olarak doğrudan kitaplığınıza kaydeder. Oxitune ile gelmeyen `yt-dlp` ve FFmpeg gerekir: kuruluysa bulunur, isterseniz winget ile kurulur. Oxitune, `yt-dlp`'nin kendi kopyasını güncel tutar (indirme ekranı açılınca, günde en çok bir kez bakılır). Yalnızca indirme hakkınız olanları indirin.
- **Uyku zamanlayıcısı, bildirim alanı ve mini oynatıcı.** Müziği bir süre sonra ya da şarkının sonunda durdurun, pencere kapalıyken bildirim alanından çalmayı sürdürün ya da Oxitune'u hep üstte duran küçük bir pencereye küçültün.
- **Çok sayıda biçim.** MP3, FLAC, OGG, WAV, AAC/M4A ve daha fazlası.
- **Senkron şarkı sözleri.** `.lrc` dosyaları ve gömülü sözler okunur; eksik olanlar [lrclib.net](https://lrclib.net)'ten bulunabilir.
- **İnternetten künye.** Eksik başlık, sanatçı, albüm ve kapak bulunur, sanatçı biyografisi gösterilir; düzeltilen etiketler dosyalara yazılabilir (ikisi de isteğe bağlı; sunucuya ait dosyalar hiç değiştirilmez).
- **10 bantlı ekolayzır** ve **spektrum / dalga formu görselleştirici**.
- **Windows entegrasyonu.** Medya tuşları, Windows medya kartı ve görev çubuğu önizlemesinde Önceki / Oynat / Sonraki düğmeleri.
- **Başka görünümler.** Varsayılan *Cam* görünümünün (bulanık camdan yüzen kenar çubuğu ve oynatıcı çubuğu, kapaktan gelen renkli arka plan, tam ekran çalan sayfası) yanında, *Ayarlar → Görünüm*'de *Oxitune*, *Modern* (koyu ve açık) ve *Klasik*.
- **Türkçe ve English.**
- **Güncellemeler GitHub'dan.** *Ayarlar → Güncellemeleri denetle* yeni kurucuyu indirir, SHA-256 sağlama toplamını doğrular ve kurar.
- **Taşınabilir veri.** Ayarlar, listeler ve kütüphane program yanındaki `oxitune-data` klasöründe durur.

## iPhone ve iPad

[`ios/`](../ios) klasöründe Oxitune'un iPhone ve iPad sürümü durur: kendi Jellyfin sunucun için SwiftUI ile yazılmış bir uygulama; listeler, arama, arka planda çalma ve çevrimdışı dinleme için indirme vardır. App Store'da yoktur; Xcode ile derleyip kendi telefonuna kurarsın. Adımlar [ios/README.md](../ios/README.md) dosyasında.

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
| `→` / `←` | 5 saniye ileri / geri sar |
| `Ctrl` + `F` | Ara |
| `Ctrl` + `M` | Mini oynatıcı |
| `Esc` | Geri dön |
| `Enter` / `Delete` | Seçili şarkıyı çal / listeden çıkar (*Modern* ve *Klasik* görünümler) |
| Medya tuşları | Oynat/duraklat, sonraki, önceki |

## Gizlilik

Oxitune internete şunlar için bağlanır; her biri *Ayarlar*'dan kapatılabilir: şarkı sözleri (lrclib.net),
künye ve kapaklar (iTunes Search API), biyografiler (Wikipedia) ve güncelleme denetimi (GitHub). Aramalar ve
güncelleme denetimi varsayılan olarak açıktır; bulunan etiketleri dosyalara yazma ve dinlemeleri
ListenBrainz'e gönderme siz açana kadar kapalıdır. Bir Jellyfin sunucusuna giriş yaparsanız o sunucuyla da konuşur. *Şarkı indir* kullanılırsa yazdığınız şarkı adları ve bağlantılar YouTube'a, Spotify bağlantıları Spotify'a gönderilir; `yt-dlp` güncellemeleri kendi GitHub sayfasından gelir. Müzik dosyalarınız bilgisayarınızdan çıkmaz.

## Kaynaktan derleme

[Rust](https://rustup.rs) (stable) kurulu olmalı.

```powershell
git clone https://github.com/mondieuu/oxitune.git
cd oxitune
cargo run --release -p oxitune
cargo test --workspace
./scripts/build-installer.ps1
```

## Teşekkür

Cam görünümü, [SIL Open Font License 1.1](../assets/fonts/Inter-LICENSE.txt) ile dağıtılan
[Inter](https://github.com/rsms/inter) yazı tipini kullanır.

## Lisans

[MIT](../LICENSE)
