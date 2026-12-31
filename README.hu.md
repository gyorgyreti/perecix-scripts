# Perecix Scripts

[In English](README.md)

Elvégzi helyetted az ismétlődő munkát a gépeden: programokat indít, kattint, gépel, webes szolgáltatásokat hív, és átadja
neked vagy az AI-dnak, ahol ember vagy gondolkodás kell. Egy script egyetlen rövid Python-fájl; a lépéseit képen látod, és
semmi nem fut, amíg pontosan azt a tartalmat jóvá nem hagytad. Windowsra. Magyarul és angolul.

- `crates/scripts-core`: a scriptek mappája, a jóváhagyás, a bemenetek (JSON Schema), a futások és a statisztika (Rust, próbákkal)
- `crates/scripts-desk`: amit egy script az asztalon tehet: ablakok, mezők, billentyűk, vágólap, a Perecix Safe másolás
  gombjai, webes kérések
- `crates/scripts-mcp`: a kis program, amelyet az AI-k indítanak (MCP); csak továbbadja a kérdéseket a futó appnak. A
  `src/guide.md` írja le az AI-nak és neked, hogyan készül egy script
- `python/perecix`: amit egy script importál: lépések, átadás, várakozás, ablakok
- `app/src-tauri`: az app (Tauri 2): jogok, tálcaikon, gyorsbillentyűk, ablakok
- `app/src`: a felület (Svelte + TypeScript)
- [perecix-common](https://github.com/gyorgyreti/perecix-common): ami a Perecix appokban közös (a fül a képernyő szélén, a
  főablak és a beállítások részei, a logó, a színek), az külön repóban van

## A legfontosabb: rendszergazdaként fut

Egy scriptnek olyan ablakban is kattintania kell, amely rendszergazdáé, például a Windows jelszókérő ablakában. A Windows ezt
csak olyan programnak engedi, amelyik maga is az, ezért **az app és benne minden script rendszergazdaként fut, és mindent
megtehet a gépen, amit te**. Ez áll közte és a baj között:

- **Csak az fut, amit jóváhagytál.** Látod a kódot, azt, hogy mi változott a legutóbbi óta, és hogy a script mit használ a
  saját bevallása szerint. A jóváhagyott tartalmat az app olyan mappában őrzi, amelyet csak rendszergazda írhat
  (`%ProgramData%\Perecix Scripts`), és azt futtatja. Ha a fájl megváltozik, a script már nincs jóváhagyva.
- **AI soha nem hagyhat jóvá semmit.** Javasolhat scriptet, elindíthatja azt, amelyiknél megengedted, és elvégezheti a maga
  lépését. Új AI-program csak akkor kapcsolódhat, ha beengedted.
- **A jelszavak a Perecix Safe-ben maradnak.** A script a Safe másolás gombját nyomja meg, és beilleszt. A jelszó nem kerül a
  scriptbe, a naplóba, és az AI-hoz sem, utána pedig törlődik a vágólapról.
- **A Ctrl+Alt+Esc mindent leállít,** azt is, amit a scriptek indítottak.
- Amit a script bevall (`uses`), azt a `perecix` modul függvényei betartatják. Maga a Python ennél többet is tudna, ezért
  jóváhagyás előtt olvasd el a kódot. Amit nem értesz, azt ne hagyd jóvá.

## Telepítés

A legegyszerűbb a [Perecix app](https://github.com/gyorgyreti/perecix-app), a 0.1.7-es verziótól. Vagy kézzel:

1. Töltsd le a `Perecix.Scripts_…_x64-setup.exe` fájlt a **Releases** oldalról
   (https://github.com/gyorgyreti/perecix-scripts/releases/latest), és indítsd el. Az app nincs aláírva, ezért a Windows
   (SmartScreen) az első alkalommal figyelmeztet: **További információ → Futtatás mindenképpen**.
2. Rendszergazdai jogot kér, mert a `Program Files` mappába kerül, ahol más program nem írhatja át.
3. Az első indításkor letölti a saját Pythonját (kb. 25 MB) a [uv](https://github.com/astral-sh/uv) segítségével, amely az
   appal együtt érkezik. A gépeden lévő Pythonhoz nem nyúl.

Ha kézzel indítod, a Windows minden alkalommal engedélyt kér. Ha a beállításokban bekapcsolod az **Indulás a géppel**
lehetőséget, akkor kérdés nélkül indul.

## Használat

- **Új script:** a + gomb, vagy tegyél egy `.py` fájlt a felhasználói mappád `Perecix Scripts` mappájába. A mellette lévő
  `<név>.schema.json` írja le a bemeneteit, ebből készít az app űrlapot.
- **Kipróbálás:** a *Próba lépésenként* minden lépés előtt megáll.
- **AI:** a Beállítások → AI-k (MCP) oldal kimásol egy üzenetet: illeszd be az AI-nak, és az beállítja magának a kapcsolatot.
  Ha a `claude` vagy a `codex` parancs elérhető a terminálban, egy kimásolható parancs is megteszi. Más, MCP-t ismerő program is jó: a parancs az app mappájában lévő `perecix-scripts-mcp.exe`.
- **A fül** a képernyő szélén a kedvenceidet indítja, a felső kis sáv pedig szól, ha te következel.

## Fejlesztés

Rust, Node 22 és Python 3.13 kell hozzá. A parancsok az [angol leírásban](README.md#development) vannak.

## Licenc

MIT, lásd [LICENSE](LICENSE). A telepítő a uv-t is tartalmazza (MIT vagy Apache 2.0, Astral Software Inc.).
