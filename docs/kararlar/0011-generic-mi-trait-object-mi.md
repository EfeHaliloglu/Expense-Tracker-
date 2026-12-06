# 0011 — Generic mi trait object mu?

- Durum: Kabul edildi
- Aşama: M06

## Bağlam
Artık iki tür ekstre okuyucu var (CSV, Excel) ve `config/bicimler.toml` dosyasına istenen sayıda biçim eklenebiliyor. Hangi okuyucunun kullanılacağı ya `--bicim` adından ya da dosyanın İÇERİĞİNDEN anlaşılıyor; yani **çalışma zamanında** belli oluyor. Bu okuyucuları nasıl tek bir listede tutup birbirinin yerine kullanacağız? M04'te repository için generic (`fn import_transactions<R: TransactionRepository>`) seçmiştik; aynı yol burada da uygun mu?

## Seçenekler
- **Generic (`fn run<P: StatementParser>(parser: &P)`)**: Derleme zamanında tipi bilinir, çağrılar satır içine açılabilir (inline), vtable yok. Ama `Vec<P>` yalnızca TEK bir somut tipi tutar; CSV ve Excel aynı listede olamaz. Hangi parser'ın seçileceği çalışma zamanında belli olduğu için çağıran yine de bir `match` ile iki dala ayrılıp her dalda ayrı kod üretmek zorunda kalır.
- **Enum (`enum AnyParser { Csv(..), Excel(..) }`)**: Hızlı, her varyantı derleyici bilir, yeni biçim eklenince `match` gösterir. Ama yeni bir okuyucu eklemek merkezi enum'u ve her `match`'i değiştirmeyi gerektirir; kapalı küme. "Eklenti gibi" genişleme istiyoruz.
- **Trait nesnesi (`Vec<Box<dyn StatementParser>>`)** ← seçilen: Farklı tipler tek listede, açık küme: yeni okuyucu yalnızca trait'i uygular. Bedeli: her çağrı vtable üzerinden dolaylı, `Box` ile heap ayırma ve trait'in dyn uyumlu olması zorunluluğu.
- **`Box<dyn Fn(&[u8]) -> ...>` closure listesi**: Çok hafif ama `name`, `detect`, `describe` gibi birden çok davranışı tek closure'a sığdıramayız; trait daha açık.

## Karar
**Parser'lar için trait nesnesi, repository için generic.** İlke: *tür çalışma zamanında seçiliyorsa `dyn`, derleme zamanında seçiliyorsa generic.*
- Repository: Uygulama başlarken hangisinin (SQLite ya da bellek) kullanılacağı derleme anında bellidir (`main` SQLite'ı, testler ikisini de seçer) ve çağrılar sıcak yol (hot path) üzerindedir. Generic doğal: dolaylılık yok, hatalar derleme zamanında.
- Parser: Tür dosya içeriğinden çalışma zamanında çıkar. Bir dosya okumanın maliyeti (disk, zip açma) vtable çağrısının yanında binlerce kat büyük; dolaylılığın hiçbir ölçülebilir bedeli yok.

Trait'i dyn uyumlu tutmak için kurallar: hiçbir metot generic olmayacak, `Self` döndürmeyecek. Bu yüzden `parse` bir `R: Read` almaz, `StatementInput` (bayt dilimi) alır.

**Algılama:** Her parser `detect` ile 0-100 güven puanı döndürür (bulunan başlık sütunlarının oranı, aşağı yuvarlanır). Karar kuralı:
1. Tam puan (100) alan TEK biçim varsa o seçilir.
2. Birden çok biçim 100 alırsa hata (belirsiz); sessizce birini seçmek yanlış içe aktarma riski taşır.
3. Hiçbiri 100 almazsa hata, mesajda en yakın İKİ biçim, puanları ve eksik sütunlarıyla gösterilir.

Algılama dosya uzantısına BAKMAZ: Excel dosyasına `.csv` adı verilmiş olabilir; Excel için ilk baytlar (zip `PK\x03\x04` ya da OLE2 imzası), CSV için kodlamanın çözülebilmesi ve başlık sütunları ölçüttür.

## Sonuçlar
- Kolaylaştırdı: Yeni biçim (CSV için yalnızca TOML bloğu, yeni dosya türü için tek bir trait implementasyonu) mevcut kodu değiştirmeden eklenir. `bicimler` komutu listeyi dolaşarak kendiliğinden çalışır.
- Zorlaştırdı: Trait'e generic metot ekleyemeyiz (E0038, bkz. M06 derleyici günlüğü). Hata ayıklarken somut tip adı `&dyn` arkasında gizli; ayırt etmek için `name()` ve `kind()` metotları var.
- **Sınırlar:** (1) Excel sayı hücreleri dosyada zaten ikili kayan noktalıdır; `f64` yalnızca `excel::number_to_money` sınır fonksiyonunda yaşar, değer en yakın kuruşa çevrilir ve kuruşun katı değilse (`1.005`) HATA verilir, sessiz yuvarlama yapılmaz. Ondan sonra her şey `Money`. (2) `.xls` ve `.xlsb` `calamine` tarafından okunur, ama elimizde sentetik bir `.xls` üreten araç olmadığı için yalnızca `.xlsx` fixture'ı ile test edildi. (3) Başlık, sayfanın ilk DOLU satırı olmak zorunda (`skip_lines` Fikir Havuzu'nda). (4) Excel'de çok sayfalı dosya için tek sayfa seçilir (`sheet`, varsayılan ilk sayfa).
- İleride: M07'de `StatementParser` ve `FormatRegistry` `cuzdan-import` crate'ine taşınır; `cuzdan-core` yalnızca `ImportReport`/`Transaction` gibi sonuç tiplerini bilir.
