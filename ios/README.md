# Oxitune (iOS)

Kendi Jellyfin sunucundaki müziği çalan iPhone ve iPad uygulaması. SwiftUI ile yazıldı, iOS 17 ve üstünde çalışır.

Uygulamada gömülü bir sunucu yoktur: ilk açılışta kendi Jellyfin adresini, kullanıcı adını ve parolanı yazarsın.

## Özellikler

- Listeler, albümler, sanatçılar, şarkılar ve türler; arama
- Favoriler ve hazır listeler: En Çok Çalınan, Son Çalınan, Son Eklenen (Jellyfin ile eşitlenir)
- Mini çalar ve tam ekran çalar, karıştırma, yineleme, arka planda çalma, kilit ekranı denetimleri
- Sıra: "Sıradaki çal", "Sıraya ekle", sırayı düzenleme; şarkılar arasında kesintisiz geçiş
- Kaldığı yerden devam, uyku zamanlayıcısı, ses dengeleme, AirPlay / ses çıkışı seçimi
- Şarkı sözleri (sunucuda varsa; zaman bilgisi olanlar çalarken ilerler)
- Listeleri ya da tek şarkıları telefona indirme (96 / 128 / 192 kbps mp3 ya da orijinal dosya) ve çevrimdışı dinleme
- Mobil veride akış kalitesi seçimi
- Çalma listesi oluşturma, yeniden adlandırma, silme, kapak değiştirme, şarkı ekleme ve çıkarma
- Şarkı indir (Vinyra): şarkı adı ya da YouTube / Spotify bağlantısı yaz, evdeki bilgisayar indirip kitaplığa eklesin (bilgisayarda Oxitune yükleme hizmeti ve yt-dlp gerekir)
- Koyu ve açık tema; Türkçe ve İngilizce
- Güncelleme denetimi: yeni sürüm çıktığını haber verir (kurulum yine Xcode ile yapılır)

## Telefona kurma

App Store'da yoktur; kaynaktan derlenir. Bir Mac, Xcode 16 ya da üstü ve bir Apple hesabı (ücretsiz olanı yeter) gerekir.

1. Depoyu indir ve `ios/Oxitune.xcodeproj` dosyasını Xcode'da aç.
2. Xcode → Settings → Accounts bölümünden Apple hesabını ekle.
3. Sol üstte Oxitune projesini, ardından Oxitune hedefini seç; "Signing & Capabilities" sekmesinde "Team" olarak kendi hesabını seç.
4. Aynı sekmede "Bundle Identifier" değerini kendine özgü bir şeyle değiştir (örneğin `com.adin.oxitune`).
5. iPhone'u kabloyla bağla. Telefonda Ayarlar → Gizlilik ve Güvenlik → Geliştirici Modu'nu aç.
6. Xcode'da hedef aygıt olarak telefonunu seç ve Çalıştır'a (⌘R) bas.
7. İlk açılışta telefonda Ayarlar → Genel → VPN ve Aygıt Yönetimi'nden geliştirici sertifikasına güven.

Ücretsiz Apple hesabıyla kurulan uygulama 7 gün sonra açılmaz olur; Xcode'dan yeniden kurman gerekir. Ücretli geliştirici üyeliğinde bu süre bir yıldır.

## Sunucu

- Jellyfin sunucusu gerekir. Adres `https://muzik.ornek.com` ya da `http://192.168.1.10:8096` biçiminde yazılır.
- "Şarkı yükle" özelliği Jellyfin'in parçası değildir; sunucuda ayrıca çalışan bir yükleme servisi ister. Servis yoksa uygulamanın geri kalanı etkilenmez.

## Geliştirme

`Tools/sahte-sunucu.py`, uygulamayı gerçek sunucu olmadan simülatörde denemek için Jellyfin'i taklit eden küçük bir sunucudur.
