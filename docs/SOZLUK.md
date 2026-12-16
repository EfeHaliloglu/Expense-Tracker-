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
| hata türü | error type | Hatayı temsil eden tip; Rust'ta hata fırlatılmaz, `Result` içinde değer olarak döner | M02 |
| `Result` | Result | `Ok(değer)` ya da `Err(hata)` taşıyan enum; başarısızlık olabilecek her fonksiyonun dönüş tipi | M02 |
| `?` operatörü | question mark operator | `Err` ise fonksiyondan hemen o hatayla döner (gerekirse `From` ile dönüştürerek); `Ok` ise değeri açar | M02 |
| tipli hata | typed error | Hatanın varyantlarını `enum` ile ayıran hata; kütüphanede `thiserror` ile yazılır | M02 |
| `From` | From | Bir tipten diğerine dönüşüm trait'i; `?` hata dönüştürmesini bununla yapar | M02 |
| trait | trait | Tiplerin uyması gereken davranış sözleşmesi; C#'taki interface'e benzer | M02 |
| ayrıştırma | parsing | Metni tipli değere çevirmek (`"45,90"` → `Money`) | M02 |
| "ayrıştır, doğrulama" | parse, don't validate | Dış veri sınırda bir kez geçerli tipe çevrilir; içeride her yerde yeniden kontrol gerekmez | M02 |
| dize | string | Metin tipi: sahipli `String` ya da ödünç `&str` | M02 |
| dize dilimi | string slice (`&str`) | Bir metnin kopyalanmadan ödünç alınan görünümü; fonksiyon parametreleri için varsayılan seçim | M02 |
| sahipli dize | owned string (`String`) | Kendi belleğine sahip, büyüyebilen metin | M02 |
| karakter kodlaması | encoding | Baytların metne nasıl çevrildiği (UTF-8, Windows-1254) | M02 |
| serileştirme çerçevesi | serde | Struct ↔ TOML/JSON dönüşümünü derleme zamanı kod üretimiyle yapan crate | M02 |
| etiketli enum | tagged enum | Hangi varyant olduğunu verideki bir alanın (`layout = "single"`) belirlediği enum gösterimi | M02 |
| yapılandırma | configuration | Kodu değiştirmeden davranışı belirleyen veri (`config/bicimler.toml`) | M02 |
| fixture | fixture | Testlerde kullanılan sabit, sentetik örnek veri dosyası (`tests/fixtures/`) | M02 |
| entegrasyon testi | integration test | `tests/` altında, kütüphaneyi dışarıdan (yalnızca `pub` API ile) deneyen test | M02 |
| kısmi sonuç | partial result | Geçerli satırların ve hataların birlikte döndürülmesi (`ImportReport`) | M02 |
| tüketen metod | consuming method | `self` alan ve nesneyi taşıyan metod; adı genelde `into_*` ile başlar | M02 |
| kural motoru | rule engine | Açıklamaya bakıp ilk uyan kuralın kategorisini seçen yapı (`RuleSet`) | M03 |
| eşleştirici | matcher | Bir metnin kurala uyup uymadığına karar veren enum (`Contains`, `StartsWith`, `Regex`) | M03 |
| normalizasyon | normalization | Metni karşılaştırmaya hazır tek biçime indirmek (`MİGROS` → `migros`) | M03 |
| düzenli ifade | regular expression (regex) | Metin kalıplarını anlatan mini dil; `\bsok\b` gibi | M03 |
| kapalı küme / açık küme | closed / open set | Varyantları kodda sabit enum / kullanıcı verisinden gelen değerler (`Category(String)`) | M03 |
| açık/kapalı ilkesi | open/closed principle | Genişlemeye açık, değişikliğe kapalı: yeni kural eklemek kodu değiştirmez | M03 |
| öncelik | priority | Çakışan kurallarda hangisinin kazanacağını belirleyen sayı; büyük olan önce | M03 |
| kararlı sıralama | stable sort | Eşit öğelerin göreli sırasını koruyan sıralama (`sort_by_key`) | M03 |
| closure | closure | Çevresindeki değişkenleri yakalayabilen adsız fonksiyon: `\|x\| x + n` | M03 |
| `Fn` / `FnMut` / `FnOnce` | Fn / FnMut / FnOnce | Closure'ın yakaladığını okuması / değiştirmesi / tüketmesi; son durumda yalnızca bir kez çağrılır | M03 |
| `HashMap` | HashMap | Anahtar → değer sözlüğü; anahtar `Hash + Eq` olmalı, dolaşma sırası belirsizdir | M03 |
| değiştirilebilir ödünç alma | mutable borrow (`&mut`) | Veriyi değiştirmek için ödünç almak; aynı anda tek `&mut`, yanında başka referans yok | M03 |
| derleyici güdümlü refactor | compiler-driven refactoring | Bir tipi değiştirip derleyici hatalarını yapılacaklar listesi olarak izlemek | M03 |

| depo | repository | Verinin nasıl saklandığını gizleyen arayüz (`TransactionRepository`) | M04 |
| port | port | Çekirdeğin dış dünyadan beklediği arayüz (trait); adaptör bunu uygular | M04 |
| adaptör | adapter | Bir portu somut teknolojiyle gerçekleyen kod (`SqliteRepository`) | M04 |
| test dublörü / sahte | test double / fake | Gerçeğin yerine geçen test nesnesi; fake gerçekten çalışan basit bir alternatiftir | M04 |
| idempotent | idempotent | Aynı işlemi birden çok kez yapmak, bir kez yapmakla aynı sonucu verir | M04 |
| parmak izi | fingerprint | Bir işlemi tanımlayan, içerikten türetilmiş anahtar; çift kaydı önler | M04 |
| migration | migration | Veritabanı şemasını sürümden sürüme taşıyan adım | M04 |
| işlem (veritabanı) | database transaction | Ya hep ya hiç çalışan SQL adımları grubu; commit ya da rollback | M04 |
| trait sınırı | trait bound | Generic tipin hangi trait'i uygulaması gerektiği: `R: TransactionRepository` | M04 |
| statik dağıtım | static dispatch | Generic kodun her somut tip için ayrı derlenmesi; çağrı derleme zamanında bilinir | M04 |
| `Drop` | Drop | Değer kapsam dışına çıkınca otomatik çalışan temizlik metodu; kaynakları (bağlantı, dosya) kapatır | M04 |
| RAII | RAII | Kaynağın ömrünü bir değerin ömrüne bağlamak; değer düşünce kaynak serbest kalır | M04 |
| yetim kuralı | orphan rule | Bir trait'i yalnızca trait'in ya da tipin kendi crate'inde implemente edebilirsin | M04 |
| rapor | report | Bir ayın harcamalarını özetleyen, biçimlendirme içermeyen veri (`MonthlyReport`) | M05 |
| sunum | presentation | Veriyi ekranda gösterme katmanı (`render`); hesaplamadan ayrıdır | M05 |
| sorgu / komut ayrımı | CQS / CQRS | Okuyan işlemler (`rapor`) ile yazan işlemleri (`ice-aktar`) ayırmak | M05 |
| bütçe | budget | Kategori başına aylık harcama limiti | M05 |
| eşik | threshold | Uyarının tetiklendiği sınır (%80 uyarı, %100 aşım) | M05 |
| `BTreeMap` | BTreeMap | Anahtarları sıralı tutan sözlük; dolaşma sırası belirlidir | M05 |
| `Ord` | Ord | Tam sıralama trait'i; `Eq` ile tutarlı olmalı | M05 |
| kesin yakalama | precise capturing (`use<..>`) | `impl Trait` dönüşünün hangi ömürleri yakaladığını açıkça söylemek | M05 |
| `move` closure | move closure | Yakaladığı değişkenleri ödünç almak yerine kendine taşıyan closure | M05 |
| artık yıl | leap year | Şubat'ın 29 çektiği yıl; kural elle değil takvim kütüphanesiyle işlenir | M05 |
| trait nesnesi | trait object (`dyn Trait`) | Somut tipi çalışma zamanında bilinen, çağrıları vtable üzerinden giden değer | M06 |
| vtable | vtable | `dyn` çağrılarında doğru metodu bulmak için kullanılan işaretçi tablosu | M06 |
| dyn uyumluluğu | dyn compatibility (object safety) | Bir trait'in `dyn` olarak kullanılabilme koşulu: generic metot ve `Self` dönüşü yok | M06 |
| statik dağıtım | static dispatch | Çağrılan fonksiyonun derleme zamanında seçilmesi (generic) | M06 |
| dinamik dağıtım | dynamic dispatch | Çağrılan fonksiyonun çalışma zamanında vtable'dan seçilmesi (`dyn`) | M06 |
| şişman işaretçi | fat pointer | Veri işaretçisi + vtable işaretçisi taşıyan `&dyn`/`Box<dyn>` | M06 |
| kayıt defteri | registry | Biçim parser'larını tek listede tutup ada ya da içeriğe göre seçen yapı | M06 |
| sezgisel algılama | heuristic detection | Dosyanın başlığına bakıp güven puanı ile biçim seçme | M06 |
| güven puanı | confidence | Bir parser'ın dosyayı ne kadar tanıdığı (0-100) | M06 |
| `Box<T>` | Box | Değeri heap'e koyan, sahipli ve sabit boyutlu işaretçi | M06 |
| çalışma alanı | workspace | Birden çok crate'i tek kökte, ortak sürüm ve kurallarla yöneten Cargo yapısı | M07 |
| sanal manifest | virtual manifest | `[package]` içermeyen, yalnızca workspace tanımlayan kök `Cargo.toml` | M07 |
| hexagonal mimari | hexagonal architecture (ports & adapters) | Çekirdeği IO'dan ayıran, bağımlılığı içe doğru tutan mimari | M07 |
| port | port | Çekirdeğin dış dünyadan beklediği yetenek sözleşmesi (trait), örn. `TransactionRepository` | M07 |
| adaptör | adapter | Bir port'un somut gerçekleştirmesi (SQLite deposu, CSV okuyucu) | M07 |
| bağımlılığın tersine çevrilmesi | dependency inversion (DIP) | Üst düzey mantığın alt düzey ayrıntıya değil soyutlamaya bağlanması | M07 |
| yeniden dışa açma | re-export (`pub use`) | Bir öğeyi başka bir yoldan erişilebilir kılma | M07 |
| özellik bayrağı | feature flag | Cargo'da bağımlılığı/kodu koşullu açıp kapatan anahtar | M07 |
| görünürlük | visibility (`pub`, `pub(crate)`, `pub(super)`) | Bir öğeyi kimlerin görebileceğini belirleyen kural | M07 |
| yapılandırılmış günlük | structured logging (`tracing`) | Metne gömülmeyen, alanlı olay kaydı | M07 |
| abone | subscriber | `tracing` olaylarını alıp yazan/işleyen bileşen | M07 |
| Elm mimarisi | Elm architecture (Model-Update-View) | Durum, olay, saf güncelleme fonksiyonu ve yalnızca okuyan görünüm; tek yönlü veri akışı | M08 |
| olay döngüsü | event loop | Olay bekleyip işleyen, gerekirse yeniden çizen ana döngü | M08 |
| efekt | effect | `update`'in yapmadığı ama yapılmasını istediği yan etki, veri olarak döner | M08 |
| ayrık alan ödüncü | split borrow | Bir yapının farklı alanlarını aynı anda ayrı ayrı ödünç alabilmek | M08 |
| iç değiştirilebilirlik | interior mutability (`RefCell`) | Ödünç kurallarını derleme yerine çalışma zamanında denetleme; bilerek kaçındık | M08 |
| RAII | RAII | Kaynağın bir değere bağlanıp değer düşünce otomatik bırakılması (`Drop`) | M08 |
| panik kancası | panic hook | Panik olunca çalışan, `std::panic::set_hook` ile kurulan işlev | M08 |
| ham mod | raw mode | Terminalin tuşları satır beklemeden ve yansıtmadan ilettiği mod | M08 |
| alternatif ekran | alternate screen | TUI için ayrılan, çıkınca eski ekranı geri getiren terminal tamponu | M08 |
| iyimser güncelleme | optimistic update | Sonucu beklemeden ekranı güncelleyip hata olursa geri eşitlemek | M08 |
| gelecek değer | Future | Henüz bitmemiş bir işin değeri; Rust'ta TEMBELDİR, `.await` edilene/poll edilene kadar çalışmaz | M09 |
| çalışma zamanı | runtime (tokio) | Future'ları iş parçacığı havuzunda süren kütüphane; standart kütüphanede yoktur | M09 |
| bloklama havuzu | blocking pool (`spawn_blocking`) | Bloklayan senkron işin async işçileri tıkamadan çalıştırıldığı ayrı iş parçacığı havuzu | M09 |
| Send | Send | Değerin başka bir iş parçacığına TAŞINABİLDİĞİNİ söyleyen işaretçi trait | M09 |
| Sync | Sync | `&T`'nin iş parçacıkları arasında PAYLAŞILABİLDİĞİNİ söyleyen işaretçi trait | M09 |
| üst-trait | supertrait | `trait A: B` ile bir trait'in başka bir trait'i şart koşması | M09 |
| `'static` sınırı | `'static` bound | Tipin kısa ömürlü ödünç içermemesi; "sonsuza kadar yaşar" demek değildir | M09 |
| paylaşımlı sahiplik | shared ownership (`Arc`) | Atomik sayaçlı, iş parçacığı güvenli referans sayımı; `Arc::clone` yalnızca sayacı artırır | M09 |
| çıkarıcı | extractor | Handler parametresinin istekten (yol, sorgu, gövde, durum) değer çıkarması | M09 |
| ara katman | middleware | İstek handler'a ulaşmadan önce çalışıp isteği geçirebilen ya da reddedebilen katman | M09 |
| veri aktarım nesnesi | DTO (data transfer object) | Dış sözleşmeyi (JSON) alan modelinden ayıran, yalnızca taşımaya yarayan tip | M09 |
| kibar kapanış | graceful shutdown | Yeni isteği almayı bırakıp süren istekleri bitirerek kapanmak | M09 |
| sabit zamanlı karşılaştırma | constant-time comparison | Süresi içeriğe bağlı olmayan karşılaştırma (zamanlama saldırısına karşı) | M09 |
| taban para birimi | base currency | Raporların ve toplamların ifade edildiği para birimi (bizde TL); yabancı tutarlar buna çevrilir | M10 |
| kur | exchange rate | Bir yabancı birimin TL karşılığı; `Rate` mikro-TL tamsayıdır | M10 |
| geri çekilmeli yeniden deneme | exponential backoff | Her başarısızlıktan sonra bekleme süresini katlayarak (1, 2, 4 sn...) yeniden denemek | M10 |
| geçici / kalıcı hata | transient / permanent error | Tekrar denenince düzelebilecek (ağ, 5xx) ya da düzelmeyecek (404, 401) hata | M10 |
| kanal | channel (`mpsc`) | Çok üreticili tek tüketicili mesaj kuyruğu; görevler arası iletişim | M10 |
| geri basınç | backpressure | Dolu kanalda üreticinin beklemesi; tüketici aşılmaz, bellek şişmez | M10 |
| iptal belirteci | `CancellationToken` | "Kapanın" sinyalini görevlere dağıtan paylaşılabilir bayrak | M10 |
| `select!` | `tokio::select!` | Birden çok async işten ilk bitenini seçen makro, diğerlerini bırakır | M10 |
| iş kümesi | `JoinSet` | Yaşatılan görevleri toplu bekleyen ve sonuçlarını veren koleksiyon | M10 |
| idempotent | idempotent | Birden çok kez uygulanınca bir kez uygulanmışla aynı sonucu veren işlem | M10 |
| sahiplenme / geri bırakma | `claim` / `release` | Uyarıyı gönderilmiş olarak atomik işaretleme / gönderilemeyince işareti silme | M10 |
| en fazla bir kez / en az bir kez | at-most-once / at-least-once | Teslim garantileri: kayıp olabilir ama kopya yok / kopya olabilir ama kayıp yok | M10 |
| numaralandırma ile dağıtım | enum dispatch | `dyn` yerine enum ile çalışma zamanında uygulama seçmek (`AnyNotifier`) | M10 |
| karşılaştırmalı ölçüm | benchmark | Kodun süresini tekrarlı ve istatistikle ölçen test (`criterion`) | M11 |
| bağlantı zamanı en iyileme | LTO (link-time optimization) | Derleyicinin crate sınırlarını aşarak satır içi açması; derleme uzar, kod hızlanabilir | M11 |
| anlamsal sürümleme | SemVer | `MAJOR.MINOR.PATCH`: uyumsuz / yeni özellik / hata düzeltmesi | M11 |
| sürekli bütünleştirme | CI (continuous integration) | Her değişiklikte derleme, lint ve testin otomatik çalışması | M11 |
| prototip | prototype | Gerçek uygulamadan önce tasarımı denemek için yapılan, tıklanabilir ama gerçek veri kullanmayan taslak | M12 |
| tasarım token'ı | design token | Renk, yazı boyutu, boşluk gibi bir tasarım değerinin adlandırılmış hâli (`vurgu`, `ikincil`); kod ham değer yerine adı kullanır | M12 |
| kontrast oranı | contrast ratio | İki rengin göreli parlaklık oranı (1:1–21:1); metin için en az 4,5:1, grafik işareti için 3:1 | M12 |
| erişilebilirlik | accessibility (a11y) | Arayüzün görme, renk algısı ya da fare kullanımı farklı olan kişilerce de kullanılabilmesi | M12 |
| WCAG | Web Content Accessibility Guidelines | Erişilebilirlik ölçütleri; kontrast eşikleri buradan gelir (AA düzeyi) | M12 |
| eş genişlikli yazı tipi | monospace font | Her karakterin aynı genişlikte olduğu yazı tipi; rakam sütunları alt alta hizalanır | M12 |
| boş durum | empty state | Gösterilecek veri yokken ekranın ne söylediği ve ne yapmayı önerdiği | M12 |
| kuru çalıştırma | dry run | Bir işlemin sonucunu, hiçbir şeyi değiştirmeden önceden hesaplayıp göstermek | M12 |
| bildirim balonu | toast | Ekranın köşesinde kısa süre görünen, işi bölmeyen bilgi mesajı | M12 |
| görev | task (`iced::Task`) | iced'de arka planda çalışan, bitince bir `Message` üreten iş; `update` onu döndürür, çerçeve yürütür | M13 |
| abonelik | subscription (`iced::Subscription`) | Dış olay kaynağını (klavye, zamanlayıcı) mesaj akışına bağlayan, çerçevenin yönettiği dinleyici | M13 |
| yan etki isteği | effect | Saf `update`'in "bunu yap" diye döndürdüğü değer; yürütmeyi kabuk yapar (`Effect::Load`) | M13 |
| widget | widget | Arayüzün yapı taşı (düğme, metin, satır); iced'de hepsi `Element`'e dönüşür | M13 |
| varlık gömme | embedding assets (`include_bytes!`) | Dosyanın baytlarını derleme zamanında ikili dosyanın içine koymak | M13 |
| sabit fonksiyon | const fn | Derleme zamanında da çalıştırılabilen fonksiyon; sonucu `const` değerlerde kullanılabilir | M13 |
| tembel statik | lazy static (`LazyLock`) | İlk erişimde bir kez hesaplanıp sonra hep aynı değeri veren `static` | M13 |
| fonksiyon işaretçisi | function pointer (`fn(A) -> B`) | Hiçbir şey yakalamayan, boyutu sabit fonksiyon değeri | M13 |
| sıfır boyutlu tip | zero-sized type (ZST) | Bellekte yer kaplamayan tip; yakalama yapmayan closure ve fonksiyon öğeleri böyledir | M13 |
| kilit zehirlenmesi | lock poisoning | Kilidi tutan iş parçacığı panik ederse `Mutex`'in sonraki `lock`'larda `Err` döndürmesi | M13 |
| monomorfizasyon sonrası hata | post-monomorphization error | Generic kod yalnızca somut bir tiple derlenince ortaya çıkan derleme hatası (ör. `const` blok denetimi) | M13 |
| tuval | canvas (`iced::widget::canvas`) | Üzerine yol, dikdörtgen ve yazı çizilen serbest çizim alanı; çizimi bir `canvas::Program` yapar | M14 |
| ilişkili tip | associated type (`type State`) | Trait'in, uygulayan tipe seçtirdiği tip; `Iterator::Item` gibi | M14 |
| geometri önbelleği | geometry cache (`canvas::Cache`) | Çizilen şekilleri saklayıp boyut ya da veri değişmedikçe yeniden çizmemek | M14 |
| birikimli toplam | cumulative sum / prefix sum | Her noktada o noktaya kadarki değerlerin toplamı; `Iterator::scan` ile | M14 |
| kayıpsız dönüşüm | lossless conversion (`From`) | Her değeri tam karşılayan tip dönüşümü; `u16 → f32` kayıpsız, `i64 → f32` değil | M14 |
| anlamlı kısım | mantissa / significand | Kayan noktalı sayının basamaklarını tutan kısmı; `f32`'de 24 bit, ~7 ondalık basamak | M14 |
| ömür parametreli yapı | struct with a lifetime (`Foo<'a>`) | Başka bir veriden ödünç alan alan taşıyan yapı; o veriden uzun yaşayamaz | M14 |
| doğrudan etiketleme | direct labeling | Açıklama kutusu yerine değeri ya da adı çizginin/çubuğun yanına yazmak | M14 |
| sarmalı aritmetik | wrapping arithmetic (`wrapping_add`) | Taşınca başa saran işlem; Rust'ta `+` debug derlemede taşınca panik eder | M14 |
| gölgeleme | shadowing | Aynı adı taşıyan yeni bir tanımın eskisini o kapsamda görünmez kılması; `let x` tekrarı da, glob'u ezen yerel tanım da böyledir | M14 |
| glob içe aktarma | glob import (`use a::*`) | Bir modülün bütün açık öğelerini içeri almak; aynı adlı yerel tanım her zaman önceliklidir | M14 |
| önceden çarpılmış alfa | premultiplied alpha | Renk kanallarının saydamlıkla çarpılmış saklanması; düz RGBA'ya `demultiply` ile dönülür | M14 |
| kararlı sıralama | stable sort (`sort_by_key`) | Eşit anahtarlı öğelerin girdideki sırasını koruyan sıralama; `sort_unstable_*` bu garantiyi vermez | M15 |
| türetilmiş veri | derived data | Durumdan her seferinde yeniden hesaplanan, ayrıca saklanmayan veri; süzülmüş tablo listesi gibi | M15 |
| sanallaştırma / satır penceresi | virtualization / windowing | Uzun listede yalnızca görünen satırları kurmak; gerisinin yerini boşluk tutar | M15 |
| ayrık alan ödünçleri | disjoint field borrows | Aynı yapının farklı alanlarını aynı anda ayrı ayrı ödünç almak; metot (`&self`) sınırını geçmez | M15 |
| değişmez (kural) | invariant | Bir tipin her zaman doğru kalması gereken koşulu; özel alanlar ve tek kurucuyla korunur | M15 |
| eksiksizlik denetimi | exhaustiveness checking | `match`'in her olası değeri kapsamasını derleyicinin zorunlu tutması | M15 |
| ad alanı | namespace | Rust'ta tipler/modüller ile değerler/fonksiyonlar ayrı ad alanlarındadır; bir `use` ikisine de ad getirebilir | M15 |
| widget işlemi | widget operation | iced'de odak, kaydırma gibi widget iç durumuna kimlikle (`Id`) ulaşan `Task` | M15 |
| doyuran dönüşüm | saturating cast (`as`) | Sığmayan değeri en yakın sınıra çeken dönüşüm; `f32 as usize`'da NaN → 0, eksi → 0 | M15 |
| komut nesnesi | command object / command pattern | Yapılan değişikliği ve tersine çevirmek için gereken eski değeri taşıyan değer; Rust'ta bir enum kolu (`edit::Command`) | M16a |
| halka tampon | ring buffer (`VecDeque`) | İki ucundan da O(1) ekleme/çıkarma yapılan kuyruk; sınırlı geçmiş için | M16a |
| giriş API'si | entry API (`BTreeMap::entry`) | "Anahtar yoksa ekle, sonra değerini ver" işini tek aramada yapan harita arayüzü | M16a |
| kimlikle eşitlik | identity equality (`Arc::ptr_eq`) | İki değerin içeriği değil, aynı bellekteki aynı değer olup olmadığı | M16a |
| önbelleğe alma | memoization | Pahalı bir hesabın sonucunu girdileriyle saklayıp girdiler değişmedikçe yeniden kullanmak | M16a |
| geçici değer | temporary value | Bir ifadenin ortasında oluşan adsız değer; ifadenin sonunda düşer (E0716) | M16a |
| geri alma | undo | Son adımın yaptığı değişiklikleri tersine çevirmek | M16a |
| kısmi başarısızlık | partial failure | Birden çok yere yazılırken bir kısmının başarılı, bir kısmının başarısız olması; geri sarma (rollback) gerekir | M16a |
| tembel yineleyici | lazy iterator | Öğesi istenene (`next`) kadar hiçbir şey hesaplamayan yineleyici; `explain` ilk eşleşmede durur | M16b |
| gölgelenen kural | shadowed rule | Eşleşen ama önündeki bir kural kazandığı için kategori veremeyen kural ("eşleşirdi, sırası gelmedi") | M16b |
| gizli tip yakalama | RPIT lifetime capture | `impl Trait` dönüşünün hangi ömürlere bağlı olduğu; edition 2024'te hepsi, 2021'de yalnızca sınırda adı geçenler | M16b |
| iki aşamalı onay | two-phase confirmation | Önce yan etkisiz önizleme, kullanıcı onaylayınca asıl yazma; vazgeçmek hiçbir şeyi geri almayı gerektirmez | M17 |
| kapsayıcı implementasyon | blanket implementation | `impl<T: A + B> C for T {}`: sınırları sağlayan her tipe bir trait'i kendiliğinden vermek; trait takma adı yerine | M17 |
| future'ı bırakmak (iptal) | dropping a future / abort | Future'ı bir daha yoklamamak; Rust'ta her `.await` kendiliğinden bir iptal noktasıdır (`Task::abortable`) | M17 |
| yarış durumu | race condition | Sonucun işlerin hangi sırada bittiğine bağlı olması; geç gelen eski bir sonucun yenisinin yerine geçmesi gibi | M17 |
| dosya seçici | file dialog | İşletim sisteminin "Aç" penceresi (`rfd::AsyncFileDialog`) | M17 |
| sürükle-bırak | drag and drop | Dosyanın pencereye bırakılması; iced'de `window::Event::FileDropped` | M17 |
| biçimi koruyarak düzenleme | format-preserving edit | Bir dosyayı ayrıştırıp yalnızca değişen yeri yeniden yazmak; yorumlar, boşluklar ve sıra aynen kalır (`toml_edit`) | M18a |
| süsleme | decor (`toml_edit::Decor`) | Bir TOML öğesinin önündeki ve arkasındaki boşluk ve yorumlar; sözdizimi ağacında öğeyle birlikte saklanır | M18a |
| güvenli dosya değiştirme | atomic file replace | Yeni içeriği yanına yazıp `rename` ile tek adımda yerine koymak; dosya hiçbir anda yarım görülmez | M18a |
| doğrusal tahmin | linear projection | "Bu hızla giderse": şimdiye kadarki harcamayı geçen güne bölüp ayın uzunluğuyla çarpmak (bölme en sonda) | M18a |
| ödüncü bölmek | borrow splitting | Aynı struct'ın farklı alanlarını aynı anda ayrı ayrı (biri `&`, biri `&mut`) ödünç almak; metot sınırından geçmez | M18a |
| odak | focus | Klavye girdisinin hangi kutuya gittiği; iced'de `widget::Id` ve `operation::focus` / `focus_next` | M18a |
| koşullu derleme | conditional compilation (`#[cfg]`, `#[cfg_attr]`) | Bir öğeyi yalnızca koşul (işletim sistemi, release/debug) tutarsa derlemek ya da bir özniteliği yalnızca o zaman uygulamak | M18b |
| alt sistem | subsystem (`windows_subsystem`) | Windows `.exe` başlığındaki alan: `console` konsol penceresi açar, `windows` açmaz | M18b |
| derleme betiği | build script (`build.rs`) | Cargo'nun paketten önce derleyip çalıştırdığı program; `cargo::` satırlarıyla Cargo'ya bilgi verir | M18b |
| kütüphane hedefi / ikili hedef | library target / binary target | Bir paketin `src/lib.rs`'i ve `src/main.rs`, `src/bin/*.rs` ikilileri; ikililer kütüphaneyi paket adıyla kullanır | M18b |
| kontrast oranı | contrast ratio | İki rengin bağıl parlaklıklarından hesaplanan 1–21 arası oran; metin için en az 4,5 (WCAG AA) | M18b |
| odak göstergesi | focus indicator | Klavye odağının hangi öğede olduğunu gösteren işaret (burada 2 px vurgu renkli kenar) | M18b |
| komut paleti | command palette | Uygulamanın eylemlerini adıyla aranıp çalıştırılabilir kılan arama kutusu (`Ctrl+K`) | M18b |
| katman | layer / overlay (`stack`) | Ekranın üstüne çizilen ikinci bir widget ağacı; `opaque` fare olaylarının alta geçmesini önler | M18b |
| küçük-sonlu | little-endian | Çok baytlı bir sayıyı en düşük baytı önce gelecek şekilde yazmak (`to_le_bytes`) | M18b |
