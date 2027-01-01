# Perecix Scripts

[In English](README.md)

Elvégzi helyetted az ismétlődő munkát a gépeden: programokat indít, kattint, gépel, webes szolgáltatásokat hív, és átadja
neked vagy az AI-dnak, ahol ember vagy gondolkodás kell. Egy script egyetlen rövid Python-fájl; a lépéseit képen látod, és
semmi nem fut, amíg pontosan azt a tartalmat jóvá nem hagytad. Windowsra és Macre; minden scriptnél látod, melyiken fut. Magyarul és angolul.

- `crates/scripts-core`: a scriptek mappája, a jóváhagyás, a bemenetek (JSON Schema), a futások és a statisztika (Rust, próbákkal)
- `crates/scripts-desk`: amit egy script az asztalon tehet: ablakok, mezők, billentyűk, vágólap, a Perecix Safe másolás
  gombjai, webes kérések
- `crates/scripts-mcp`: a kis program, amelyet az AI-k indítanak (MCP); csak továbbadja a kérdéseket a futó appnak. A
  `src/guide.md` írja le az AI-nak és neked, hogyan készül egy script
- `python/perecix`: amit egy script importál: lépések, átadás, várakozás, ablakok
- `app/src-tauri`: az app (Tauri 2): jogok, tálca- vagy menüsorikon, gyorsbillentyűk, ablakok
- `app/src`: a felület (Svelte + TypeScript)
- [perecix-common](https://github.com/gyorgyreti/perecix-common): ami a Perecix appokban közös (a fül a képernyő szélén, a
  főablak és a beállítások részei, a logó, a színek), az külön repóban van

## A legfontosabb: egy script megteheti, amit te

**Windowson rendszergazdaként fut.** Egy scriptnek olyan ablakban is kattintania kell, amely rendszergazdáé, például a Windows jelszókérő ablakában. A Windows ezt
csak olyan programnak engedi, amelyik maga is az, ezért **az app és benne minden script rendszergazdaként fut, és mindent
megtehet a gépen, amit te**.
**Macen a te jogaiddal fut,** soha nem rendszergazdaként. A macOS egyszer kérdez, amikor egy script először kattintana vagy
gépelne egy másik programban: **Rendszerbeállítások → Adatvédelem és biztonság → Kisegítő lehetőségek**. A script megvárja,
aztán magától megy tovább. A saját jelszókérő ablakát a macOS egyetlen programnak sem engedi kitölteni, így scriptnek sem.

Ez áll egy script és a baj között:

- **Csak az fut, amit jóváhagytál.** Látod a kódot, azt, hogy mi változott a legutóbbi óta, és hogy a script mit használ a
  saját bevallása szerint. A jóváhagyott tartalomról az app másolatot őriz, és azt futtatja. Ha a fájl megváltozik,
  a script már nincs jóváhagyva. Windowson a másolatok mappáját csak rendszergazda írhatja (`%ProgramData%\Perecix Scripts`).
  Macen (`~/Library/Application Support/Perecix Scripts`) csak te nyithatod meg, de ez a te nevedben futó más programot nem
  állít meg.
- **AI soha nem hagyhat jóvá semmit.** Javasolhat scriptet, elindíthatja azt, amelyiknél megengedted, és elvégezheti a maga
  lépését. Új AI-program csak akkor kapcsolódhat, ha beengedted.
- **A jelszavak a Perecix Safe-ben maradnak.** A script a Safe másolás gombját nyomja meg, és beilleszt, utána a jelszó
  törlődik a vágólapról. Vagy kiolvassa azt, amit a Safe-ben engedélyeztél neki (a Safe 1.3.0-tól, összekötés: Beállítások ›
  Safe), bejegyzésenként, és csak a jóváhagyott tartalmával. Az app ilyenkor kiveszi a jelszót a naplóból, az
  eredményből és a hibákból, így AI sem kapja meg. Ha egy script szándékosan átalakítja vagy elküldi, azt ez nem veszi
  észre, ezért nézd meg, mit csinál vele.
- Ha a Safe futás közben zárva van, a script megvár. Csak azt használhatja tovább, amit ugyanabban a futásban már kiolvasott,
  legfeljebb 24 óráig, és csak ha a Safe szerint még szabad.
- **A Ctrl+Alt+Esc** (Macen **⌃⌥Esc**) **mindent leállít,** azt is, amit a scriptek indítottak.
- Amit a script bevall (`uses`), azt a `perecix` modul függvényei betartatják. Maga a Python ennél többet is tudna, ezért
  jóváhagyás előtt olvasd el a kódot. Amit nem értesz, azt ne hagyd jóvá.

## Telepítés

A legegyszerűbb a [Perecix app](https://github.com/gyorgyreti/perecix-app), a 0.1.7-es verziótól. Vagy kézzel.

Windowson:

1. Töltsd le a `Perecix.Scripts_…_x64-setup.exe` fájlt a **Releases** oldalról
   (https://github.com/gyorgyreti/perecix-scripts/releases/latest), és indítsd el. Az app nincs aláírva, ezért a Windows
   (SmartScreen) az első alkalommal figyelmeztet: **További információ → Futtatás mindenképpen**.
2. Rendszergazdai jogot kér, mert a `Program Files` mappába kerül, ahol más program nem írhatja át.
3. Az első indításkor letölti a saját Pythonját (kb. 25 MB) a [uv](https://github.com/astral-sh/uv) segítségével, amely az
   appal együtt érkezik. A gépeden lévő Pythonhoz nem nyúl.

Ha kézzel indítod, a Windows minden alkalommal engedélyt kér. Ha a beállításokban bekapcsolod az **Indulás a géppel**
lehetőséget, akkor kérdés nélkül indul.

Macen (macOS 14 vagy újabb, Apple chip vagy Intel):

1. Töltsd le ugyanonnan a `Perecix.Scripts_…_universal.dmg` fájlt, nyisd meg, és húzd az appot az **Alkalmazások** mappába.
2. Az app nincs Apple-tanúsítvánnyal aláírva. Kattints rá duplán → **Kész**, majd **Rendszerbeállítások → Adatvédelem és
   biztonság → Megnyitás mindenképpen**. Ez csak egyszer kell.
3. Itt is letölti a saját Pythonját. Az ikonja a menüsorban van.

## Használat

- **Új script:** a + gomb, vagy tegyél egy `.py` fájlt a felhasználói mappád `Perecix Scripts` mappájába. A mellette lévő
  `<név>.schema.json` írja le a bemeneteit, ebből készít az app űrlapot.
- **Kipróbálás:** a *Próba lépésenként* minden lépés előtt megáll.
- **Saját ablak:** egy script megnyithat egy saját táblázatot vagy űrlapot, és azzal dolgozik tovább, amit ott beállítasz. Ha bezárod az
  ablakot, a script semmit nem kap vissza. Az ablakban lévő oldal nem éri el az internetet, a fájljaidat és a Safe-et sem. A megírása az (angol)
  [útmutatóban](crates/scripts-mcp/src/guide.md#a-window-of-the-scripts-own) van.
- **AI:** a Beállítások → AI-k (MCP) oldal kimásol egy üzenetet: illeszd be az AI-nak, és az beállítja magának a kapcsolatot.
  Ha a `claude` vagy a `codex` parancs elérhető a terminálban, egy kimásolható parancs is megteszi. Más, MCP-t ismerő program is jó: a parancs az app mappájában lévő `perecix-scripts-mcp.exe`,
  Macen a `/Applications/Perecix Scripts.app/Contents/MacOS/perecix-scripts-mcp`.
- **Ugyanazok a scriptek minden gépeden:** a Beállítások → Szinkronizálás oldalon Google-fiókkal jelentkezhetsz be. A scriptek a saját
  Drive-od rejtett mappájába kerülnek, titkosítva, így a Google sem tudja elolvasni őket. A másik gépeden egyszer be kell írni a kódot,
  amelyet ez a gép mutat. Ha a kód már egyik gépen sincs meg, a gépen lévő scriptekkel kezdheted újra. Te választod ki, melyik mehet fel, és az új scripteknél az alkalmazás megkérdezi. Ami érkezik, az a másik gépen is csak a jóváhagyásod
  után fut. A jóváhagyások, a futások és a statisztika ott maradnak, ahol keletkeztek.
- **A fül** a képernyő szélén a kedvenceidet indítja, a felső kis sáv pedig szól, ha te következel.

## Fejlesztés

Rust, Node 22 és Python 3.13 kell hozzá. A parancsok az [angol leírásban](README.md#development) vannak.

## Licenc

MIT, lásd [LICENSE](LICENSE). A telepítő a uv-t is tartalmazza (MIT vagy Apache 2.0, Astral Software Inc.).
