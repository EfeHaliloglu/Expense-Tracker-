# CLAUDE.md — Walleteria (Rust öğrenme projesi)

## Bu proje ne?

Walleteria (kod adı `cuzdan`), banka ekstrelerini içe aktaran, harcamaları kurallarla kategorize eden, aylık rapor ve bütçe uyarısı veren bir uygulama.
Görünen ad Walleteria'dır; crate'ler, `cuzdan` komutu, ortam değişkenleri ve veri yolları kod adını kullanır (ADR 0021).

Asıl amaç uygulamanın kendisi değil: **Rust'ı ve sistem tasarımını bu projenin kodunu okuyarak öğreniyorum.**
Kodu sen yazıyorsun, ben okuyup öğreniyorum. Her kararda öncelik sırası şu:

1. **Anlaşılırlık:** Okuyan bir öğrenci için en açık çözümü seç. Zekice ama kapalı tek satırlıklar yerine açık kod yaz.
2. **Doğruluk:** Testler, hata yönetimi ve kenar durumları eksiksiz olsun.
3. **İdiomatik Rust:** Topluluğun gerçekten kullandığı kalıpları kullan. "C# gibi yazılmış Rust" değil, gerçek Rust öğrenmek istiyorum.
4. **Performans ve kısalık** en son gelir.

## Hakkımda

- Rust bilmiyorum. Kodu okuyarak öğreniyorum; alıştırmalar dışında sıfırdan yazmıyorum.
- Bildiğim diller: **C#, JavaScript**  ← _(kendine göre düzenle)_
- Kavramları bu dillerle kıyaslaman işime çok yarar.
- Kod hakkında soru sorduğumda önce kısa cevap ver, sonra koddan örnek göster. Cevap kalıcı olarak faydalıysa ilgili öğrenme notuna ekle.

## Yol haritası ve çalışma düzeni

- Tüm aşamalar `ROADMAP.md` dosyasında. **Aşamaları sırayla, her seferinde tek aşama olarak** uygula.
- Sırası gelmemiş ileri kavramları kullanma (ör. M09'dan önce async, M06'dan önce trait object). Kaçınılmazsa en basit hâlini kullan ve `[OGREN]` yorumuyla "bunu MXX'te detaylı göreceğiz" de.
- Kapsamı genişletme. Aklına iyi bir fikir gelirse ROADMAP.md'nin sonundaki **Fikir Havuzu**'na ekle ama uygulama.
- Bir aşama çok büyürse ikiye bölmeyi öner (MXXa / MXXb) ve bana sor.

### Her aşamanın akışı

1. **Başlarken:** ROADMAP'teki aşamayı oku. Bana 5–10 maddelik kısa bir plan sun: hangi dosyalar, hangi kavramlar, hangi crate'ler. **Onayımı bekle.**
2. **Geliştirirken:** Küçük ve anlamlı commit'ler at. Her commit tek bir adım olsun; `git log` bir hikâye gibi okunmalı.
3. **Derleyici günlüğü tut:** Geliştirirken öğretici bir derleyici hatası alırsan (özellikle borrow checker, lifetime, trait bound) hatanın kısaltılmış hâlini ve nasıl çözdüğünü not et, aşama notundaki "Derleyici Günlüğü" bölümüne ekle. Benim için en değerli kısımlardan biri bu.
4. **Bitirirken:** Aşağıdaki "Bitti tanımı"nı uygula, sonra **dur**. Bana hangi dosyaları hangi sırayla okumam gerektiğini içeren kısa bir özet ver. Ben "devam" demeden sonraki aşamaya geçme.

### Bitti tanımı (her aşama için)

- [ ] `cargo fmt --check` temiz
- [ ] `cargo clippy --all-targets -- -D warnings` temiz
- [ ] `cargo test` geçiyor ve yeni mantığın testleri var
- [ ] ROADMAP'teki kabul kriterleri sağlanıyor
- [ ] `docs/ogrenme/MXX-<konu>.md` yazıldı (şablon aşağıda)
- [ ] Yeni tasarım kararları için ADR yazıldı (`docs/kararlar/`)
- [ ] `docs/SOZLUK.md` ve `docs/MIMARI.md` güncellendi
- [ ] ROADMAP.md'deki "İlerleme" listesinde aşamanın kutusu işaretlendi
- [ ] Son commit atıldı ve git etiketi kondu: `git tag mXX` (ör. `m03`)
- [ ] Aşama commit'leri ve etiket GitHub'a push edildi: `git push origin main --tags` (kalıcı izin: her aşama bitiminde sormadan push et)

## Dil kuralları

- **Kod tanımlayıcıları İngilizce olacak** (tip, fonksiyon, değişken ve modül adları). Rust ekosisteminin standardı bu; kütüphanelerle ve dokümantasyonla uyumlu kalsın.
- **Türkçe olanlar:** yorumlar, doc yorumları (`///`, `//!`), dokümanlar ve kullanıcıya görünen CLI mesajları.
- Bir teknik terim ilk geçtiğinde İngilizcesini parantez içinde yaz, örneğin "ödünç alma (borrowing)". Terimi `docs/SOZLUK.md` dosyasına da ekle.

## Yorum kuralları

Bu bir öğrenme projesi. Yorumlar normal bir projedekinden yoğun olabilir, **ama her yorum bir şey öğretmeli.**
Açık olanı tekrarlama (`// sayacı bir artır` gibi yorumlar yok). "Ne yapıldığı" yerine **"neden"** ve **"Rust'ta bu neden böyle"** sorularını açıkla.

Aranabilir olmaları için şu etiketleri kullan. Etiketler ASCII olsun ki `git grep -n "\[OGREN\]"` ile bulunabilsin:

| Etiket | Ne zaman |
|---|---|
| `// [OGREN]` | Bir Rust kavramını açıklarken. Kavramı **ilk geçtiği yerde detaylı** anlat; sonraki yerlerde tek satır ve referans yeterli: `// [OGREN] ödünç alma (borrowing) — bkz. docs/ogrenme/M01` |
| `// [TASARIM]` | Bir tasarım kararının gerekçesi. Varsa alternatifleri ve neden seçilmediklerini de yaz. |
| `// [DIKKAT]` | Tuzaklar, sık yapılan hatalar, beklenmedik davranışlar (ör. Türkçe `İ`/`ı` harflerinin küçük harfe dönüşümü). |
| `// [KIYAS]` | C# / JavaScript ile karşılaştırma: "C#'taki interface'e benzer ama…" |

- Public API'lere Türkçe `///` doc yorumu yaz. Anlamlı yerlerde çalışan örnek (doc test) de ekle.
- Her dosyanın başına `//!` ile 2–4 satırlık bir modül açıklaması koy: bu modül ne yapar ve mimaride nerede durur.

## Kod kuralları

- Edition 2024, kararlı (stable) Rust kullan. `unsafe` yok.
- Test dışı kodda `unwrap()` ve `expect()` kullanma. Durum gerçekten imkânsızsa `expect("neden imkânsız olduğu")` ve bir `[DIKKAT]` yorumu kullanabilirsin.
- Borrow checker'ı susturmak için `.clone()` kullanma. Klonlamak gerçekten doğru çözümse bunun nedenini `[OGREN]` yorumuyla açıkla.
- Hata yönetimi: Kütüphane kodunda `thiserror` ile tipli hata enum'ları kullan. `anyhow` yalnızca `main`/CLI katmanında olsun (M02'de tanıtılacak).
- Yeni bir crate eklemeden önce gerçekten gerekli olup olmadığını düşün. Eklersen `cargo add` kullan ve aşama notunda "neden bu crate, alternatifleri neler" sorusunu cevapla.
- Para için **asla `f64` kullanma** (bkz. M01 ve ilgili ADR).

## Gizlilik

- Gerçek banka ekstrelerim `data/` klasöründe durur ve bu klasör `.gitignore` içinde. **Onları asla commit'leme, içeriklerini log'a basma, testlere kopyalama.**
- Testlerde yalnızca `tests/fixtures/` altındaki sentetik (uydurma) veriler kullanılır.
- API anahtarları ve bot token'ları ortam değişkenlerinden veya `.env` dosyasından okunur; `.env` de `.gitignore` içinde.

## Dokümantasyon yapısı

```text
docs/
  ogrenme/      # Her aşama için öğrenme notu: M00-kurulum.md, M01-alan-modeli.md ...
  kararlar/     # ADR'ler: 0001-para-icin-tamsayi-kurus.md ...
  MIMARI.md     # Güncel mimari + mermaid diyagramı (her aşamada güncellenir)
  SOZLUK.md     # Terim sözlüğü: Türkçe ↔ İngilizce, kısa tanım, ilk geçtiği aşama
```

### Öğrenme notu şablonu: `docs/ogrenme/MXX-<konu>.md`

```markdown
# MXX — <Başlık>

## 1. Bu aşamada ne yaptık?
Kullanıcı gözünden 3–5 cümle. Uygulama artık neyi yapabiliyor?

## 2. Kodu okuma sırası
Hangi dosya, hangi fonksiyon, hangi sırayla ve neden. (Satır numarası verme; dosya + fonksiyon/tip adı ver.)

## 3. Tasarım kararları
Kısa özet + ilgili ADR bağlantıları.

## 4. Derleyici günlüğü
Geliştirirken alınan öğretici hatalar: hata mesajı (kısaltılmış) → neden oldu → nasıl çözüldü → ne öğretiyor.

## 5. İleri okuma
The Rust Book / Rust by Example / ilgili crate dokümanlarındaki bölümler.
```

Notlar kısa tutulur: `println!`, `match`, `Vec` gibi temel ve açık şeyler ayrıca anlatılmaz. Yalnızca gerçekten yeni, kafa karıştırıcı ya da Rust'a özgü kavramlar (ownership, lifetime, trait bound gibi) kısaca açıklanır; asıl açıklamalar kod içindeki `[OGREN]` yorumlarında durur.

### ADR şablonu: `docs/kararlar/NNNN-<baslik>.md`

```markdown
# NNNN — <Karar başlığı>

- Durum: Kabul edildi | Yerini aldı: NNNN
- Aşama: MXX

## Bağlam
Hangi problemi çözmeye çalışıyoruz?

## Seçenekler
Her seçenek için artılar / eksiler.

## Karar
Neyi seçtik ve neden?

## Sonuçlar
Neyi kolaylaştırdı, neyi zorlaştırdı, ileride neyi değiştirmemiz gerekebilir?
```

## Komutlar

```bash
cargo run -- <alt-komut>                      # uygulamayı çalıştır
cargo test                                    # tüm testler
cargo fmt                                     # biçimlendir
cargo clippy --all-targets -- -D warnings     # lint
cargo doc --open                              # doc yorumlarından dokümantasyon
git grep -n "\[OGREN\]"                       # öğrenme yorumlarını listele
```
