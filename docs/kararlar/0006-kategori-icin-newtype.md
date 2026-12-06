# 0006 — Kategori için `enum` yerine `Category(String)` newtype

- Durum: Kabul edildi. M01'deki kapalı `Category` enum'unun yerini aldı.
- Aşama: M03

## Bağlam
M01'de kategoriler 8 varyantlı bir `enum`'du. M03'te kategoriler `config/kurallar.toml` dosyasından gelmeye başladı: kullanıcı yeni bir kategori eklemek istediğinde Rust kodunu değiştirip yeniden derlemek zorunda kalmamalı.

## Seçenekler
- **Kapalı `enum` (mevcut)**: Yazım hatası imkânsız (`Category::Markt` derlenmez), her `match` eksik kategoriyi derleyiciyle yakalar, `Copy` olduğu için kopyalama sorunu yok. Ama TOML'daki `"Market"` metnini varyanta eşleyen bir tablo gerekir, her yeni kategori kod değişikliği ve yeniden derleme demektir.
- **`enum` + `Custom(String)` varyantı**: Bilinen kategoriler tipli, diğerleri açık. İki gösterim aynı şeyi söyleyebilir (`Groceries` ile `Custom("Market")`); eşitlik, sıralama ve `Display` için ek kod gerekir. Karmaşıklık kazancı küçük.
- **`Category(String)` newtype**: Kategori kullanıcı verisidir, kod değil. Kod değişmeden genişler. Bedeli: yazım hataları derleyici tarafından yakalanmaz ve `Copy` kaybolur.

## Karar
**`Category(String)` newtype**, alanı özel. `Category::new` adı kırpar ve boş adı `CategoryError::Empty` ile reddeder ("parse, don't validate": var olan her `Category` geçerlidir). `Hash`, `Eq`, `Ord` türetilir; `HashMap` anahtarı ve sıralama için gerekli.

- Büyük/küçük harf **duyarlıdır**: `"Market"` ve `"market"` farklıdır. Otomatik birleştirme yapılmadı (M02'de başlıklar için verdiğimiz "akıllı eşleştirme yok" kararıyla tutarlı).
- `"Diğer"` özel bir ad: kategorisiz harcamaların özetlerdeki karşılığı (`Category::other()`).
- "Açık/kapalı ilkesi": yeni kategori eklemek mevcut kodu değiştirmeyi gerektirmez, yalnızca yapılandırmayı.

## Sonuçlar
- Kolaylaştırdı: Yeni kategori = TOML'a bir blok. SQLite'a (M04) düz metin olarak yazılabilir.
- Zorlaştırdı:
  - `Copy` kayboldu: `.clone()` ya da `as_ref()` gerekti (derleyici `E0507` ile gösterdi; bkz. M03 öğrenme notu).
  - `Category::ALL` ve kapsamlı `match` kayboldu. "Her kategoriyi gez" için sabit bir liste yok; gerekirse kural listesinden türetilir.
  - Kurallarda `"Markt"` yazım hatası sessizce yeni bir kategori yaratır. Çözüm fikri: M05'te bütçe tanımlarını bilinen kategori adlarına karşı doğrulamak.
- Gelecek: M05'te bütçeler kategori adına bağlanacak; adın değişmesi hem kuralı hem bütçeyi etkiler.
