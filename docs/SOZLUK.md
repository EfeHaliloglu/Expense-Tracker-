# Sözlük

| Türkçe | İngilizce | Tanım | İlk aşama |
|---|---|---|---|
| paket | package | `Cargo.toml` ile tanımlanan, bir veya daha fazla crate içeren birim | M00 |
| crate | crate | Rust'ın derleme birimi: bir kütüphane ya da çalıştırılabilir program | M00 |
| modül | module | Bir crate içindeki ad alanı ve görünürlük sınırı (`mod`) | M00 |
| makro | macro | Derleme zamanında kod üreten yapı; `println!` gibi `!` ile biter | M00 |
| derive makrosu | derive macro | `#[derive(...)]` ile bir tip için trait implementasyonu üretir | M00 |
| alt komut | subcommand | `cuzdan merhaba` içindeki `merhaba` gibi komut satırı komutu | M00 |
| değer nesnesi | value object | Kimliği değil değeri önemli olan küçük tip; `Money` gibi | M01 |
| newtype | newtype | Tek alanlı sarmalayıcı struct; ayrı bir tip olur, maliyeti sıfırdır | M01 |
| sahiplik | ownership | Her değerin tek bir sahibi vardır; sahip kapsam dışına çıkınca değer silinir | M01 |
| taşıma | move | Sahipliğin başka bir değişkene ya da fonksiyona geçmesi | M01 |
| ödünç alma | borrowing | Sahipliği almadan `&` ile referans vermek | M01 |
| dilim | slice | Bir dizinin bir kısmına bakış: `&[T]` | M01 |
| ömür | lifetime | Bir referansın geçerli kaldığı süre; `'a` ile gösterilir | M01 |
| ömür eleme | lifetime elision | Derleyicinin ömürleri kurallara göre kendisinin çıkarması | M01 |
| `Copy` | Copy | Atamada taşınmak yerine bit bit kopyalanan basit tipler | M01 |
| yineleyici | iterator | `.iter().filter().map().sum()` gibi zincirlenebilen değer akışı | M01 |
| birim test | unit test | Kodla aynı dosyada, `#[cfg(test)]` içinde duran test | M01 |
