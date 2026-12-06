# 0017 — Ölçüme dayalı optimizasyon, sürüm profili ve yayın düzeni

- Durum: Kabul edildi
- Aşama: M11

## Bağlam
M11 "ölçmeden optimizasyon yapılmaz" kuralıyla başlıyor. Üç soru var: (1) neyi ölçeriz ve sonuç bir şey değiştirmeye değer mi, (2) `release` profilini nasıl ayarlarız, (3) başkalarının kullanabileceği hâle getirmek için yollar ve CI nasıl olmalı.

## Ölçümler (100.000 sentetik işlem, `cargo bench`, Windows, tek makine)
| Ölçüm | Varsayılan release | `lto=thin`, `codegen-units=1` |
|---|---|---|
| kategorile (8 kural) | 41,9 ms | 34,0 ms |
| aylık rapor | 0,80 ms | 0,76 ms |
| CSV ayrıştır | 63,4 ms | 67,1 ms |
| biçim algıla (100k satırlık dosya) | 7,3 ms | 7,7 ms |
| SQLite'a yaz (bellekte) | 249 ms | 256 ms |
| SQLite'tan bir ay oku | 3,9 ms | 3,9 ms |

## Seçenekler
1. **Hiçbir şeyi değiştirme.** Hepsi bir saniyenin çok altında; 100.000 işlem tek kullanıcılı bir kişisel bütçe için yıllarca yetecek veridir (günde ~30 işlem × 10 yıl ≈ 110.000).
2. **Profil ayarı (`lto`, `codegen-units`).** Tek ölçülebilir kazanç kategorilemede (%19); diğerleri gürültü sınırında (±5%). Bedeli: daha uzun release derlemesi.
3. **Algoritma/yapı değişikliği** (ör. `Category`'yi `Arc<str>` yapıp işlem başına `String` kopyasını kaldırmak, biçim algılamada yalnızca başlık baytlarını çözmek, `rusqlite` toplu `INSERT`). Hepsi kod karmaşıklığı ve API değişikliği getirir.

## Karar
**Seçenek 2'yi uygula, Seçenek 3'ü yapma.** Profil ayarı tek satırlık, geri alınabilir ve ölçülmüş bir kazanç; ama darboğaz **bulamadık**: en yavaş işlem (SQLite'a 100.000 satır yazmak, 0,25 sn) zaten tek bir işlem (transaction) içinde hazırlanmış ifadeyle yapılıyor ve işlem başına ~2,5 µs. Gerçek kullanımda (dosyaya yazma) süreyi disk senkronizasyonu belirler, kodumuz değil. Okuyucuya mesaj: ölçüm, "optimize edecek bir şey yok" sonucunu da verebilir ve bu geçerli bir sonuçtur. Karmaşıklık eklemeyi haklı çıkaracak bir kullanıcı sorunu yok.

`panic = "abort"` bilerek kullanılmadı: `spawn_blocking` ve testler panik yakalama davranışına dayanır.

**Yollar:** `directories` ile `config/` ve `data/` yalnızca depo klasöründeyken yerel; aksi hâlde işletim sistemi klasörleri (Windows `%APPDATA%\cuzdan`, Linux `~/.config/cuzdan` ve `~/.local/share/cuzdan`). Karar mantığı dosya sistemine bakmayan saf fonksiyonlarda (test edilebilir). Açık bayrak her zaman kazanır. İlk kurulumda OS klasörü boştur; kullanıcı `config/*.toml` dosyalarını oraya kopyalar (hata mesajı aranan yolu gösterir).

**CI:** GitHub Actions, 3 işletim sistemi; `fmt`, `clippy -D warnings`, `test`, benchmark'ların yalnızca derlendiği doğrulanır (çalıştırmak yavaş ve gürültülü). `v*` etiketlerinde release ikilisi derlenip artifact olarak yüklenir.

**Sürümleme:** SemVer; `0.2.0` (M11). Aşama etiketleri (`mXX`) öğrenme izidir, sürüm etiketleri (`vX.Y.Z`) yayındır; iki ayrı kavram.

## Sonuçlar
- Kolaylaştırdı: Gerçek rakamlarla konuşabiliyoruz; ileride bir değişiklik performansı bozarsa `cargo bench` ile fark görülür. İşletim sistemi klasörleri kurulu programı depodan bağımsız yapar.
- Sınırlar: (1) Ölçümler tek makinede ve tek çalıştırmada; CI'da benchmark çalıştırılmıyor, kıyaslama otomatik değil. (2) Veritabanı bellekte ölçüldü; disk üzerindeki yazma süresi ölçülmedi. (3) CI iş akışı yerelde çalıştırılamadığı için yalnızca söz diziminden doğrulandı, ilk gerçek çalışmasında düzeltme gerekebilir. (4) Release ikilisi yüklemesi `cargo-dist` değil basit artifact yükleme; kurulum betiği, imza ve GitHub Release sayfası yok. (5) `data/` yolu ilk çalıştırmada yoksa oluşturulur ama `config/` OS klasörü otomatik doldurulmaz.
