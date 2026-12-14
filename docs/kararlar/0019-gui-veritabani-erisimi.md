# 0019 — Masaüstü arayüzünde veritabanı erişimi

- Durum: Kabul edildi
- Aşama: M13

## Bağlam
iced arayüzü tek bir iş parçacığında çizer ve olayları işler. `update` ya da `view` içinde
yapılan her engelleyici (blocking) çağrı pencereyi dondurur: SQLite'tan 100.000 işlem okumak
birkaç yüz milisaniye sürerse o süre boyunca pencere sürüklenemez, düğmeler basılmaz. Depomuz
(`TransactionRepository`, `SqliteRepository`) ise senkron (ADR 0014). Soru: senkron depoyu
arayüz iş parçacığını bloklamadan nasıl kullanırız, ve bağlantıyı kim tutar?

İki ek kısıt var:
- `rusqlite::Connection` `Send`'dir ama `Sync` değildir: başka iş parçacığına taşınabilir, iki iş
  parçacığından aynı anda kullanılamaz.
- iced, uygulama değerini (`App`) kendisi tutar ve `update`'e `&mut` verir; arka plandaki bir
  görev (`Task`) `App`'e erişemez, yalnızca sonunda bir `Message` üretebilir.

## Seçenekler
1. **Tek bağlantı, `Arc<Mutex<R>>`; her yükleme `Task::perform` + `tokio::task::spawn_blocking`.**
   - Artı: API'deki desenin aynısı (ADR 0014); öğrenilecek yeni bir şey yok, yalnızca yeni bir yer.
     Depo generic kalır: `InMemoryRepository` ile test, `SqliteRepository` ile gerçek kullanım.
     Yazma işlemleri (M16) aynı kilitten geçeceği için seri olur; SQLite zaten tek yazıcılıdır.
   - Eksi: Okumalar da seri. Uzun bir içe aktarma (M17) kilidi tutarken ay değiştirmek bekler.
2. **Her yüklemede yeni bağlantı açmak** (`SqliteRepository::open(path)` görev içinde).
   - Artı: Kilit yok; okumalar paralel olabilir.
   - Eksi: GUI crate'i dosya yolunu ve `cuzdan-store`'u bilmek zorunda kalır: depo artık dışarıdan
     verilen bir port değil, GUI'nin kendisinin kurduğu somut bir tip olur. Boş veritabanında
     bellek deposuyla açılış (ilk açılış ekranı) ayrı bir kod yolu ister. Her açılışta şema
     denetimi ve göç (migration) kontrolü çalışır.
3. **Aktör iş parçacığı:** depoyu tek bir uzun ömürlü iş parçacığı sahiplenir, istekler bir kanal
   (`mpsc`) üzerinden gelir, cevaplar `oneshot` kanalla döner.
   - Artı: Kilit yok; bağlantı hiç iş parçacığı değiştirmez (`Send` bile gerekmezdi). Sıra
     doğal olarak korunur.
   - Eksi: İstek/cevap enum'ları, kanal kurulumu ve kapanış yönetimi: şu an tek bir okuma işlemi
     varken fazla tören. `mpsc` kanalını M10'da (`cuzdan-worker`) tek yönlü kullandık; burada
     her isteğe bir cevap kanalı da gerekirdi.
4. **`update` içinde doğrudan çağırmak.**
   - Artı: En basit kod.
   - Eksi: Pencere donar; ölçüm gerektirmeyecek kadar açık bir hata. Reddedildi.

## Karar
**Seçenek 1.**
- `App<R>` depoyu `Arc<Mutex<R>>`, yapılandırmayı `Arc<GuiConfig>` olarak tutar.
- `State::update` saftır ve yan etkiyi bir değer olarak döndürür (`Effect::Load(ay)`). `App`
  bunu `Task::perform(load_in_background(...), Message::Loaded)`'a çevirir.
- `load_in_background` kilidi yalnızca `spawn_blocking` içindeki senkron blokta tutar; hiçbir
  `.await` boyunca tutmaz. Bu yüzden `tokio::sync::Mutex` değil `std::sync::Mutex`.
- Yükleme mantığı (`data::load`) ayrı ve saf: depo alır, `Loaded` döndürür. Testleri
  `InMemoryRepository` ile, iş parçacığı olmadan çalışır.
- Kilit zehirlenmesi yok sayılır (`PoisonError::into_inner`): depo işlemleri yarım kalmaz.
  Görevin paniği (`JoinError`) ise hata ekranında gösterilir.
- Hata mesaja `String` olarak girer: `RepositoryError` `Clone` değil ve arayüzün ondan tek
  ihtiyacı gösterilecek metin.
- Veritabanı dosyası yoksa `cuzdan-cli` `InMemoryRepository` verir: okuma komutları dosya
  oluşturmaz (M05), kullanıcı "Defter boş" ekranını görür.

## Sonuçlar
- Kolaylaştırdı: GUI crate'i `cuzdan-store`'a bağımlı değil; depo tipini bilmez. TUI, API ve GUI
  aynı port ve aynı çekirdek fonksiyonlarını kullanır. `update`'in bütün dalları pencere açmadan
  test edilir.
- Zorlaştırdı: Arka arkaya hızlı ay değişimlerinde istekler kilit sırasıyla işlenir. Bunu
  `State`'teki `reloading` bayrağı sınırlar: yükleme sürerken ikinci basış yok sayılır, yani
  aynı anda en fazla bir yükleme vardır.
- İleride değişebilir: M17'de uzun içe aktarma sırasında arayüzün okumaya devam etmesi gerekirse
  ikinci bir salt okunur bağlantı (SQLite WAL) ya da Seçenek 3 (aktör) düşünülür. Karar
  `App::perform` ve `load_in_background` dışına sızmadığı için değişiklik bu iki yerle sınırlı kalır.
