# 0007 — Kural eşleşme sırası ve çakışma çözümü

- Durum: Kabul edildi
- Aşama: M03

## Bağlam
Bir açıklama birden çok kurala uyabilir. Örnek: `KAHVECİ ŞOK`, hem `"kahve"` (Yeme-İçme) hem `\bsok\b` (Market) kurallarına uyar. Hangi kategori seçilmeli, ve bu seçim kullanıcıya nasıl öngörülebilir olmalı?

## Seçenekler
- **Dosyadaki sıraya göre ilk eşleşen**: En basit. Ama öncelik, dosyada kuralları yer değiştirerek ifade edilir; büyük dosyada neyin neyi ezdiği gizlenir.
- **Açık `oncelik` sayısı; eşitlikte dosya sırası**: Öncelik görünür bir alan. Eşitlikte sonuç yine kesindir. Bedeli: kullanıcının bir sayı seçmesi gerekir.
- **En özgül eşleşme (en uzun kalıp, puanlama)**: "Akıllı" ama açıklaması zor ve sürpriz üretir (`"market"` mi `"migros market"` mi?). Hata ayıklaması zor.
- **Birden çok kategori (etiket)**: Gerçek bir ihtiyacı çözer ama M05'teki bütçe hesaplarını (bir harcama iki bütçede mi sayılacak?) karmaşıklaştırır. Kapsam dışı.

## Karar
**Açık `oncelik` (büyük sayı önce, yazılmazsa 0); eşitlikte dosyada önce yazılan kazanır; ilk eşleşen kural kategoriyi belirler.**

- Sıralama kural kümesi kurulurken **bir kez** ve **kararlı** (`sort_by_key`, `Reverse(priority)`) yapılır. `categorize` yalnızca "ilk eşleşeni bul" der.
- Eşleştirme normalize edilmiş metin üzerinde yapılır (`normalize`): harf büyüklüğü ve Türkçe harfler önemsizdir.
- `iceren`/`baslar` kalıpları yüklenirken normalize edilir. `regex` kalıpları **edilmez** (`\d` gibi kaçışlar bozulmasın); regex küçük ASCII harflerle yazılır.
- Boş kalıp ya da boş liste **hata**dır: her şeyle eşleşip tüm kuralları sessizce gölgeleyeceği için.
- Yapılandırma `deny_unknown_fields` ile okunur; `icern = [...]` gibi bir yazım hatası sessizce yutulmaz.
- Elle atanmış kategoriler kurallarla ezilmez (`categorize_all` yalnızca `None` olanları doldurur).

## Sonuçlar
- Kolaylaştırdı: Davranış öngörülebilir ve test edilebilir (`higher_priority_wins_even_if_listed_later`, `equal_priority_first_in_file_wins`).
- Zorlaştırdı: "Hangi kural eşleşti?" bilgisi şu an dışarı verilmiyor; hata ayıklama için kullanıcı kuralları elle gözden geçirir. Fikir Havuzu'na `--acikla` eklendi.
- Dikkat: `iceren` bir alt dizgi arar (`"sok"`, `"sokak"` içinde de geçer). Kısa kelimeler için kelime sınırlı regex (`\bsok\b`) önerilir; `config/kurallar.toml` başındaki yorumda uyarı var.
- Gelecek: Tutar koşulu (alıştırma) ve çoklu etiket gerekirse `Matcher` yeni varyantlarla genişler; mevcut kurallar bozulmaz.
