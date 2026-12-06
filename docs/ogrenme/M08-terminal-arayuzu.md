# M08 — Terminal arayüzü (TUI)

## 1. Bu aşamada ne yaptık?
`cuzdan tui` etkileşimli bir arayüz açıyor: **1 Özet** (toplamlar, kategori tablosu, bütçe durumu), **2 İşlemler** (ay ay, kaydırma ve `/` ile arama), **3 Kategorisiz** (tüm aylar). Bir işlemde `Enter` ile kategori yazarsın; kategorisiz bir işleme ilk kez kategori verince "Bunun için kural oluşturayım mı?" sorusu gelir, kalıbı düzenleyip onaylarsan kural `config/kurallar.toml`'a eklenir ve aynı kalıba uyan diğer kategorisiz işlemler de otomatik kategorilenir. Kısayollar ekranın altında, moda göre değişerek durur. Tüm mantık terminal olmadan testlenebiliyor.

## 2. Kodu okuma sırası
1. `crates/cuzdan-tui/src/state.rs` (en önemlisi): `Screen`, `Mode`, `Key`, `Event`, `Effect`, `AppState`; sonra `update` ve `handle_*` fonksiyonları; sonra `visible_transactions` (split borrow açıklaması). Testleri okuyunca arayüzün davranışı anlaşılır.
2. `crates/cuzdan-tui/src/view.rs`: `render` ve `render_summary` / `render_list` / `render_status` / `footer_hint`. Testlerde `TestBackend` ile çizimin nasıl sınandığına bak (`draw` yardımcısı).
3. `crates/cuzdan-tui/src/app.rs`: `dispatch` (olay → update → efektler → sonuç olayları), `execute`, `append_rule`, `map_key`, `run`.
4. `crates/cuzdan-tui/src/terminal.rs`: `TerminalGuard` (`Drop`) ve `install_panic_hook`.
5. Çekirdekte: `TransactionRepository::set_category` (`cuzdan-core/src/repository.rs`, SQLite karşılığı `cuzdan-store/src/sqlite.rs`), `rules::suggest_pattern` ve `rules::new_rule_toml`.
6. `crates/cuzdan-cli/src/main.rs`: `Command::Tui` ve `run_tui`.

**Kavram haritası:**
- Elm mimarisi (Model/Update/View, efektler veri olarak): `state.rs` + `app::dispatch`
- Enum ile durum makinesi: `state::Mode`
- `&mut self` ile durum güncelleme ve `mem::take`: `finish_assign`, `finish_confirm_rule`
- Ayrık alan ödüncü (split borrow): `visible_transactions` ve `AppState::visible`
- `Rc<RefCell<..>>` yerine tek sahip: `state.rs` içindeki `[TASARIM]` yorumu
- `Drop`/RAII ve panik kancası: `terminal.rs`

## 3. Tasarım kararları
- [0013](../kararlar/0013-elm-mimarisi-ve-tui-durumu.md): Elm mimarisi, efektlerin veri olması, durumun tek sahibi, iyimser güncelleme, kural dosyasına ekleme (yazmadan önce doğrulama).
- **Alıştırma yapıldı:** `/` ile açılan arama kutusu (açıklama ve kategori adında, Türkçe harf duyarsız). Bir sonraki alıştırma: arama sonucunda eşleşen kısmı vurgula (`Span` ile).
- Port'a `set_category` eklemek bir tasarım kararı: elle atama "kural motorunun işi" değil, depoya yazılan bir olgu. Parmak izi değişmediği için aynı ekstreyi yeniden yüklemek atamayı bozmaz (sözleşme testi: `recategorized_transaction_is_not_imported_again`).

## 4. Derleyici günlüğü

**E0506, ödünçteyken atama (deney, `state.rs`)**
Geliştirirken almadım; `reset_selection` içine bilerek `let visible = state.visible();` ekleyip çıktıyı kaydettim, sonra geri aldım.
```text
error[E0506]: cannot assign to `state.selected` because it is borrowed
387 |     let visible = state.visible();
    |                   ----- `state.selected` is borrowed here
388 |     state.selected = 0;
    |     ^^^^^^^^^^^^^^^^^^ `state.selected` is assigned to here but it was already borrowed
389 |     let _first = visible.first();
    |                  ------- borrow later used here
```
Neden: `AppState::visible(&self)` durumun TAMAMINI ödünç alır; dönen liste yaşadığı sürece hiçbir alan değiştirilemez (`selected` bile, oysa liste ona hiç bakmıyor). Derleyici metodun imzasına bakar, gövdesine değil. Çözüm: `visible_transactions(&state.transactions, state.screen, state.month, &state.filter)` gibi ALANLARI tek tek ödünç alan serbest fonksiyon; dönen liste yalnızca `state.transactions`'a bağlı kalır, `state.selected` serbesttir. Öğrettiği: UI kodunda "bütün durumu ödünç alan yardımcı metot" klasik bir tuzaktır; hesaplamayı alan alan açılmış bir fonksiyona taşı. Aynı fikir `finish_assign` içinde olumlu da çalışır: `transaction` (`state.transactions`'tan `iter_mut`) canlıyken `state.effects.push(..)` serbest, çünkü iki ayrı alan.

**`unused_workspace_dependencies` uyarısı (gerçek)**
Yeni crate'i `[workspace.dependencies]`'e eklediğim hâlde hiçbir üye ona bağımlı değildi: `warning: unused workspace dependency 'cuzdan-tui'`. Cargo kullanılmayan ortak bağımlılığı bildiriyor. `cuzdan-cli` bağımlılık olarak ekleyince kayboldu. Öğrettiği: ortak bağımlılık tablosu da temiz tutulmalı; Cargo bunu denetliyor.

**Test hataları (gerçek, derleyici değil)**
- `suggest_pattern("NETFLIX.COM")` `"netflix.com"` döndürüyordu: kelimeleri yalnızca boşlukla ayırmıştım. Çözüm: harf/rakam olmayan her karakterde ayır.
- Arama testinde `"x"` aradım ama `NETFLIX`'te de `x` var, "sonuç yok" beklentisi yanlıştı. Test verisinde bilerek var olmayan `"zz"` kullandım.
- İki `app` testinde kural akışı için ikinci `Enter`'ı (ilki kategoriyi kaydeder, ikincisi kuralı onaylar) yazmayı unutmuştum.
Hepsi mantık düzeltmesi; önemli olan, bu hataların bir terminal açmadan, milisaniyeler içinde bulunabilmesi.

**ratatui API'si**
Bu kez ilk denemede derlendi: `Table`, `Row`, `Tabs`, `Layout::vertical([..]).areas(..)` ve `ratatui::crossterm` yeniden dışa açımı 0.30 sürümüyle eşleşti (M06'daki `comfy-table` deneyiminden sonra önce kaynağı kontrol etmiştim: `~/.cargo/registry/src/.../ratatui-0.30.2`).

## 5. İleri okuma
- The Rust Book: 15.5 (`RefCell<T>` ve iç değiştirilebilirlik: neden kaçındığımızı görmek için), 8.2 (`String`), 10.3 (ömürler), 15.3 (`Drop`)
- Rust by Example: `mem::take`/`mem::replace` için standart kütüphane dokümanı (`std::mem`)
- `ratatui` dokümanı: "Concepts" (immediate mode rendering, layout), "Elm architecture" örneği; crossterm: `KeyEventKind`
- Elm Architecture rehberi (Model, Update, View)
- **Not (dürüst sınır):** TUI'yi gerçek bir terminalde elle çalıştıramadım (bu ortamda etkileşimli terminal yok). `cargo run -- tui` ile ilk denemede özellikle ham modun açılıp kapanmasına, `Ctrl+C` ve `q` ile çıkışa ve paniğin terminali bozmadığına GÖZLE bak.
