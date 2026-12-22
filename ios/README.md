# Oxitune (iOS)

Kendi Jellyfin sunucundaki müziği çalan iPhone ve iPad uygulaması. SwiftUI ile yazıldı, iOS 17 ve üstünde çalışır.

Uygulamada gömülü bir sunucu yoktur: ilk açılışta kendi Jellyfin adresini, kullanıcı adını ve parolanı yazarsın.

## Özellikler

- Ana sayfa: hazır listeler, son çalınanlar, son eklenen albümler, favoriler ve çalma listeleri
- Listeler, albümler, sanatçılar, şarkılar ve türler; arama ve son aramalar
- Albüm ve sanatçı favorileme (Jellyfin ile eşitlenir)
- Akıllı listeler: yıl, tür, sanatçı, çalma sayısı, eklenme tarihi gibi kurallara göre kendiliğinden dolar (yalnızca telefonda durur)
- Çalma listeleri için klasörler (yalnızca telefonda durur)
- Widget: ana ekranda çalan şarkı, çal / sonraki düğmeleri ve son albümler; kilit ekranında çalan şarkı
- Şarkı satırını sağa çekince sıraya ekleme, sola çekince favorileme
- Şarkıyı ya da seçilen sözleri kart olarak paylaşma
- Favoriler ve hazır listeler: En Çok Çalınan, Son Çalınan, Son Eklenen (Jellyfin ile eşitlenir)
- Mini çalar ve tam ekran çalar, karıştırma, yineleme, arka planda çalma, kilit ekranı denetimleri
- Sıra: "Sıradaki çal", "Sıraya ekle", sırayı düzenleme; şarkılar arasında kesintisiz geçiş
- Kaldığı yerden devam, uyku zamanlayıcısı, ses dengeleme, AirPlay / ses çıkışı seçimi
- Şarkı sözleri (sunucuda varsa; zaman bilgisi olanlar çalarken ilerler)
- Listeleri ya da tek şarkıları telefona indirme (96 / 128 / 192 kbps mp3 ya da orijinal dosya) ve çevrimdışı dinleme
- Mobil veride akış kalitesi seçimi
- Çalma listesi oluşturma, yeniden adlandırma, silme, kapak değiştirme, şarkı ekleme ve çıkarma
- Koyu ve açık tema; Türkçe ve İngilizce
- Güncelleme denetimi: yeni sürüm çıktığını haber verir (kurulum yine Xcode ile yapılır)

## Telefona kurma

App Store'da yoktur; kaynaktan derlenir. Bir Mac, Xcode 16 ya da üstü ve bir Apple hesabı (ücretsiz olanı yeter) gerekir.

1. Depoyu indir ve `ios/Oxitune.xcodeproj` dosyasını Xcode'da aç.
2. Xcode → Settings → Accounts bölümünden Apple hesabını ekle.
3. Sol üstte Oxitune projesini seç. "Oxitune" ve "OxituneWidget" hedeflerinin ikisinde de "Signing & Capabilities" sekmesinde "Team" olarak kendi hesabını seç.
4. Solda "PROJECT" altındaki Oxitune'u seç, "Build Settings" sekmesinde `OXITUNE_BUNDLE_ID` değerini kendine özgü bir şeyle değiştir (örneğin `com.adin.oxitune`). Uygulama ve widget kimliklerini buradan alır; "Bundle Identifier" alanlarına dokunma.
5. iPhone'u kabloyla bağla. Telefonda Ayarlar → Gizlilik ve Güvenlik → Geliştirici Modu'nu aç.
6. Xcode'da hedef aygıt olarak telefonunu seç ve Çalıştır'a (⌘R) bas.
7. İlk açılışta telefonda Ayarlar → Genel → VPN ve Aygıt Yönetimi'nden geliştirici sertifikasına güven.

Ücretsiz Apple hesabıyla kurulan uygulama 7 gün sonra açılmaz olur; Xcode'dan yeniden kurman gerekir. Ücretli geliştirici üyeliğinde bu süre bir yıldır.

## Sunucu

- Jellyfin sunucusu gerekir. Adres `https://muzik.ornek.com` ya da `http://192.168.1.10:8096` biçiminde yazılır.
- "Şarkı yükle" özelliği Jellyfin'in parçası değildir; sunucuda ayrıca çalışan bir yükleme servisi ister. Servis yoksa uygulamanın geri kalanı etkilenmez.

## Geliştirme

`Tools/sahte-sunucu.py`, uygulamayı gerçek sunucu olmadan simülatörde denemek için Jellyfin'i taklit eden küçük bir sunucudur.
