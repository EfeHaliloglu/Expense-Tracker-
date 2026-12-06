# 0013 — TUI için Elm mimarisi ve durumun sahipliği

- Durum: Kabul edildi
- Aşama: M08

## Bağlam
Terminal arayüzü etkileşimlidir: tuş basılır, durum değişir, ekran yeniden çizilir, bazen de diske ya da veritabanına yazılır. Bu mantığı nasıl yapılandırırız ki (1) gerçek bir terminal olmadan test edilebilsin, (2) Rust'ın ödünç alma kurallarıyla savaşmayalım, (3) M09'daki API ile aynı çekirdeği kullanabilelim?

## Seçenekler
- **Olay işleyicilerinde doğrudan iş yapmak** (tuş → depoya yaz → ekranı güncelle, hepsi `main` döngüsünde): En az kod, ama test için gerçek terminal ve depo gerekir; mantık ile çizim iç içe geçer.
- **`Rc<RefCell<AppState>>` ile paylaşımlı değiştirilebilir durum** (C#/JS'teki "nesne her yerden değiştirilir" modeline en yakını): Widget'lar ve işleyiciler durumu doğrudan değiştirir. Ödünç kuralları çalışma zamanına ertelenir; aynı anda iki `borrow_mut` PANİKtir ve "kim neyi ne zaman değiştirdi" izlenemez.
- **Elm mimarisi: Model, Update, View** ← seçilen: tek durum değeri (`AppState`), olaylar (`Event`), saf `update(state, event) -> state` ve yalnızca okuyan `render(&state)`. Yan etkiler `update` içinde yapılmaz, `Effect` olarak durumda biriktirilir ve kabuk (`app::dispatch`) yürütüp sonucu yeni bir `Event` olarak geri verir.
- **Hazır bir TUI çerçevesi (örn. bileşen/widget ağacı olan)**: Daha çok özellik, ama öğrenme hedefi (durum yönetimi ve sahiplik) çerçevenin arkasında kaybolurdu.

## Karar
Elm mimarisi. Kurallar:
1. **Durumun tek sahibi olay döngüsüdür.** `update` durumu değer olarak alır (move) ve geri verir; görünüm yalnızca `&AppState` görür. `Rc`/`RefCell` yok.
2. **`update` saftır:** terminal, disk, saat, veritabanı yok. Aynı durum + aynı olay = aynı sonuç. Bu yüzden tuş basma bir enum değeri yazmaktır ve tüm etkileşim senaryoları (arama, atama, kural önerisi, kaydırma) terminalsiz testle sınanır.
3. **Efektler veridir** (`Effect::SetCategory`, `AppendRule`, `Reload`). `update` "şunu yapılmasını istiyorum" der; yapan kabuk. Sonuç `Event::Loaded / Notice / Failed` olarak `update`'e geri döner (tek yönlü akış).
4. **Terminalden bağımsız tuş tipi** (`state::Key`): `update` crossterm'u tanımaz; çeviri `app::map_key`'te, Windows'un çift tuş olayı (Press/Release) ve AltGr gibi tuzaklar tek yerde çözülür.
5. **İyimser güncelleme:** kategori atanınca ekran HEMEN güncellenir, depo yazımı efekt olarak arkadan gelir; yazım başarısız olursa kabuk depodan yeniden yükler (`Reload`) ve hatayı gösterir, yani ekran gerçekle yeniden eşitlenir.
6. **Depo yalnızca port üzerinden:** `cuzdan-tui` SQLite'ı bilmez, `run<R: TransactionRepository>` generic'tir (ADR 0011: derleme zamanında seçilen bağımlılık → generic). Bu aşama için port'a `set_category(id, &Category) -> Result<bool>` eklendi; hem bellek hem SQLite gerçekleştirmesi aynı sözleşme testinden geçer.
7. **Kural önerisi:** Kategorisiz işleme ilk kez kategori verilince kalıp önerilir (`rules::suggest_pattern`: normalize edilmiş açıklamanın ilk anlamlı kelimesi) ve kullanıcı düzenleyebilir. Onaylanınca `kurallar.toml`'a blok EKLENİR (dosya baştan yazılmaz: yorumlar korunur). Eklemeden önce "mevcut dosya + yeni blok" kural ayrıştırıcısından geçirilir; geçersizse dosyaya hiç dokunulmaz. TOML kaçışı elle değil `toml::Value` ile yapılır (kalıpta `"` ya da ters bölü olsa da dosya bozulmaz).
8. **Terminalin geri yüklenmesi iki katmanlı:** `Drop` ile RAII nöbetçisi (`TerminalGuard`) ve panik kancası. Kanca mesajdan ÖNCE terminali geri yükler; yoksa mesaj alternatif ekranda kaybolur.

## Sonuçlar
- Kolaylaştırdı: 43 testin hiçbiri terminal açmaz. `view::render` bellekteki `TestBackend`'e çizilip metin olarak sınanır. `update` ve `dispatch` (depo + geçici dosya ile) tüm akışı kapsar. Aynı durum/olay modeli M09'daki API için de yol gösterir.
- Zorlaştırdı: Her yeni etkileşim üç yere dokunur (Event/Effect, `update`, `render`) ve efektlerin sonucunu olaya çevirmek ek kod ister. Küçük bir arayüz için ağır görünebilir; bedeli, test edilebilirlik ve açık veri akışıdır.
- Sınırlar: (1) Gerçek terminalde elle denemeyi bu geliştirme ortamında yapamadım (etkileşimli terminal yok); terminal kurulum/kapanış kodu (`TerminalGuard::enter`, `restore_terminal`) yalnızca panik kancası testiyle ve kod incelemesiyle doğrulandı, ilk gerçek çalıştırmada gözle denenmeli. (2) `change_text` hem `cuzdan-cli` hem `cuzdan-tui`'de tekrarlandı (ortak bir yere taşıma Fikir Havuzu'nda). (3) Özet her karede `MonthlyReport::build` ile yeniden hesaplanır; on binlerce işlemde ölçülüp önbelleğe alınabilir. (4) Geri alma (undo) ve kategori otomatik tamamlama yok.
- İleride: M09'da API aynı `set_category` portunu kullanabilir; `Effect` fikri M10'daki bildirim/arka plan işleriyle yeniden karşımıza çıkacak.
