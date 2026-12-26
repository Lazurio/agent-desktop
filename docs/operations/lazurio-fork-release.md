# Lazurio distribuce agent-desktop

`Lazurio/agent-desktop` je veřejný distribuční fork
[vercel-labs/agent-desktop](https://github.com/vercel-labs/agent-desktop)
(Apache-2.0). Lazurio z něj bere engine, kterým agenti z Prostředí ovládají
aplikace na počítači člověka přes rozhraní přístupnosti systému. Desktopové
aplikace Lazuria ho přibalují jako pomocný proces: dnes utilita Lazurio Agent
Desktop ([Lazurio/lazurio-agent-desktop](https://github.com/Lazurio/lazurio-agent-desktop)),
později pomocník Lazurio App (rozhodnutí 0240, 0241 a 0248 v rejstříku
`Lazurio/LazurioPlatform:docs/decision-register.md`). Fork nese jen opravy,
které tyto aplikace potřebují dřív, než je vydá upstream. Každou opravu kódu
enginu zároveň nabízí upstreamu pull requestem (oddíl Patche a upstream níž);
patche samotné distribuce (verze, workflow vydání, CI vydávaných cílů, tento
dokument) zůstávají jen tady.

## Model: rolling distribution patch-stack

Stejně jako `Lazurio/t3code`, `Lazurio/OpenMausBot` a `Lazurio/agent-browser`:

- `main` je čitelný snapshot právě publikované distribuce: přesný upstream
  release tag a nad ním jen aktuální, významově oddělené commity Lazuria.
- Historickou a rollback autoritou jsou chráněné neměnné release tagy
  `vX.Y.Z-lazurio.N`, ne `main`. Tag se nikdy nepoužije znovu.
- `main` smí nahradit jen Organization Admin, přesným
  `--force-with-lease=refs/heads/main:<sha starého main>`, po zeleném CI
  kandidáta, se schválením přesného headu kandidáta a až když starý `main`
  drží release tag. Jedinou úlevou je jednorázový bootstrap: první nahrazení
  `main` z upstream commitu `54855b6225aec00da4ac65e2d0362fd41cd9fcb3`
  (upstream `main` při založení forku, bez commitů Lazuria). Release tag ho
  nedrží, ale nic se neztratí: je předkem `v1.3.1`, takže první nahrazení je
  fast-forward a `git log <nový main>..54855b6` je prázdný.

## Vydávané cíle

| Cíl | Soubor vydání | Obsah archivu | Proč |
| --- | --- | --- | --- |
| `aarch64-apple-darwin` | `agent-desktop-vX.Y.Z-lazurio.N-aarch64-apple-darwin.tar.gz` | `agent-desktop`, `agent-desktop-macos-helper` | Macy s Apple silicon |
| `x86_64-apple-darwin` | `agent-desktop-vX.Y.Z-lazurio.N-x86_64-apple-darwin.tar.gz` | `agent-desktop`, `agent-desktop-macos-helper` | Macy s procesorem Intel |
| `x86_64-pc-windows-msvc` | `agent-desktop-vX.Y.Z-lazurio.N-x86_64-pc-windows-msvc.tar.gz` | `agent-desktop.exe` | Windows 11 x64 |

Jsou to přesně cíle, pro které utilita engine přibaluje, a systémy, pro které
rozhodnutí 0248 chystá Lazurio App GEN4. Vedle archivů vydání nese jen
`SHA256SUMS`.

Na macOS hledá engine pomocnou binárku (schránka) jen ve své složce a jen pod
přesným jménem `agent-desktop-macos-helper`; jinou cestu přijme jen absolutní
z proměnné `AGENT_DESKTOP_MACOS_HELPER_PATH`, a to se stejným jménem souboru.
Proto archiv drží binárky vedle sebe pod jmény, která potřebují za běhu. Jsou
to i jména, pod kterými je staví cargo, takže archiv má stejné rozložení jako
`target/<target triple>/release/`. Binárky s příponou cíle vedle sebe by engine
nenašel. Archivy balí a kontroluje `scripts/lazurio-release-archive.sh`:
`check` archiv rozbalí do čisté soukromé složky, ověří verzi a na macOS nechá
rozbalený engine přečíst schránku s prázdným `PATH`. Projde jen tehdy, když
engine pomocnou binárku najde a dosáhne na ni. Negativní kontrola položí
pomocnou binárku pod jméno s příponou cíle a musí skončit chybou nalezení
(`clipboard_helper_invalid`). Kontrolu spouští workflow vydání na každém
archivu před nahráním a CI forku na každém kandidátovi (joby `Test` a `Test
(Windows)`).

Pomocnou binárku engine ověřuje podle cesty. `discover` přečte identitu
souboru (zařízení, inode, vlastníka, práva, jediný odkaz, ACL a každou
nadřazenou složku) a odmítne cestu, v níž by soubor nebo některou nadřazenou
složku mohl vyměnit někdo jiný než vlastník nebo root. Složku, kam smí zapisovat i ostatní, přijme jen se
sticky bitem, protože v ní cizí účet soubor jiného vlastníka přejmenovat ani
smazat nemůže. Mezi touto kontrolou a spuštěním ale zůstává okno: engine
spustí soubor podle cesty a identitu ověří znovu až po startu. Soubor vyměněný
v tom okně tedy poběží a druhá kontrola ho zastaví jen tehdy, když výměnu ještě
uvidí. Výměnu, kterou někdo hned vrátí, nepozná, a vyměněný proces může mezitím
z ukončované skupiny procesů odejít. Vyměnit soubor může jen vlastník nebo
root, tedy někdo, kdo už má práva člověka, a proto je to přijaté omezení
(Lazurio/agent-desktop#30). Spustit přesně zkontrolovaný soubor přes jeho
deskriptor se nepodařilo: na macOS 26.6.2 (arm64) skončil `posix_spawn` cesty
`/dev/fd/N` chybou `EACCES`, ať byl soubor otevřený `O_RDONLY`, nebo `O_EXEC`.
Jiné způsoby ani jiné verze macOS ten pokus neověřoval. Spuštění pozastaveného
pomocníka s kontrolou běžícího obrazu by okno zavřelo, ale přineslo by nový
způsob selhání, totiž pozastavené pomocníky po pádu enginu. Riziko dál zmenší
soukromá kopie pomocníka, kterou engine dostane od aplikace přes
`AGENT_DESKTOP_MACOS_HELPER_PATH` (Lazurio/lazurio-app#107).

Jediný dnešní konzument, utilita Lazurio Agent Desktop, staví engine ze zdroje
(`scripts/build-engine.sh`) a binárky kopíruje jako sidecary Tauri do
`src-tauri/binaries/<název>-<target triple>`. Tauri při balení příponu cíle
odstraní a obě binárky položí vedle sebe do `Contents/MacOS/`, tedy do
rozložení, které engine potřebuje. Když utilita přejde ze stavby ze zdroje na
vydání, archiv rozbalí a stejnými řádky `cp` jako dnes z `target/<target
triple>/release/` binárky zkopíruje do `src-tauri/binaries/`. Tato změna patří
do jejího repozitáře.

Nevydává se Linux ani Windows ARM64. Prostředí na serveru agent-desktop
neinstalují a desktopovou aplikaci pro Linux ani Windows ARM64 Lazurio zatím
nestaví. Až ji bude stavět, cíl přibude do vydání i do brány CI.

## Aktuální báze a patche

Báze: upstream `v1.3.1` (`b0b7277bea09b770ef9d1fb45aad667bc432cd57`, vydaný
2026-11-13). Je to první báze distribuce; `main` před ní byl upstream commit
`54855b6` bez vlastních commitů.

Patche v pořadí, v jakém leží nad bází:

| Commit | Co dělá | Proč ho nese Lazurio | Kdy zmizí |
| --- | --- | --- | --- |
| `fix(macos): tolerate stable processless AppKit records in complete inventories` | Bridge u záznamu `NSRunningApplication` s `pid <= 0` hlásí v `skipped` i to, co ho ještě identifikuje: `terminated`, jméno, bundle ID, spustitelný soubor a čas spuštění. Takový záznam nedělá inventář neúplným, jen když se jeho identita nezmění mezi dvěma po sobě jdoucími kontrolami úplnosti téže operace (jedna smyčka opakovaného čtení; mimo ni a z jiné operace se nic neporovnává) a když buď je ukončený, nebo nese jméno, bundle ID i spustitelný soubor a žádný z nich na hledanou aplikaci nesedí. S živým záznamem zůstává neúplné hledání aplikace, kterou může znamenat, každé hledání, když záznamu některý z těch tří údajů chybí, i úplný inventář všech aplikací. Bez opravy `launch`, `find` a další příkazy závislé na inventáři opakují pokusy až do `application_inventory_unstable`. | Na skutečném Macu NSWorkspace držel takový záznam pro Preview a engine pak nespustil ani nenašel žádnou aplikaci. Upstream opravu nemá. Stejná změna je odeslaná upstreamu jako vercel-labs/agent-desktop#684 (otevřený, z větve `upstream/macos-stable-processless-records` tohoto forku). vercel-labs/agent-desktop#553 (otevřený, jiný přispěvatel) řeší užší případ: bridge zahodí záznam bez procesu jen s `terminated == YES`. | Až upstream vydá #684 nebo jinou opravu, se kterou takový záznam inventář neblokuje |
| `chore(lazurio): distribution version …` | Verze `X.Y.Z-lazurio.N` všude, kde ji upstream drží (`Cargo.toml`, `Cargo.lock`, `npm/package.json`). Upstreamový `release.yml` (npm a vydání upstreamu) běží jen ve `vercel-labs/agent-desktop`. | Distribuce se vydává tady, ne na npm | Zůstává |
| `chore(lazurio): release workflow and distribution contract` | `.github/workflows/lazurio-release.yml`, `scripts/lazurio-release-archive.sh`, tento dokument, poznámka v README a CI i na větvích `candidate/**` | Vydání s atestací, které aplikace Lazuria pinují | Zůstává |
| `ci(lazurio): the CI of the shipped targets` | Joby `Test (Linux)`, `Test (Windows ARM64)` a `Windows lib-test parity` běží jen ve `vercel-labs/agent-desktop`; matice `FFI Panic Guard` nemá řádky pro Linux a Windows ARM64; joby `Test` a `Test (Windows)` zabalí a zkontrolují archiv vydání | Distribuce tyto cíle nevydává a brána CI jsou joby vydávaných cílů. Kroky jobů zůstávají v souboru, protože testy upstreamu čtou text `ci.yml`. | Až distribuce začne vydávat Linux nebo Windows ARM64 |
| `fix(macos): extend a scroll area's clip back to content that starts before its frame` a oprava z review `fix(macos): measure a scroll area's content only from a child list read in full` | Scroll area ořezává viewport svých potomků svým rámečkem. Výjimka platí jen v ose, ve které nemá scrollbar (ani skrytý): když se tam její obsah (sjednocení rámečků přímých potomků bez jejích vlastních scrollbarů a bez prvků s nulovým rozměrem) vejde do rámečku, překrývá se s ním a nepřesahuje jeho konec, ale začíná před jeho začátkem, posune se začátek ořezu zpět na začátek obsahu. Konec rámečku ořezává vždy. Obsah, který rámeček přesahuje, leží celý mimo něj nebo přesahuje jeho konec, ořezává rámeček jako dřív, stejně jako neznámý obsah (víc než 256 potomků, potomek bez rámečku nebo chyba čtení) a seznam potomků, který traversal lokátoru načetl jen do svého rozpočtu. Platí to pro stav `offscreen` ve snapshotu, živou kontrolu viditelnosti před akcí, hit-test a volbu směru posunu do zobrazení. | Na macOS 26 hlásí SwiftUI `AXScrollArea` v ose, ve které se obsah vejde, rámeček, který končí u konce skutečného viewportu, ale začíná až za jeho začátkem (šířka obsahu místo šířky viewportu). Engine pak hlásil viditelné prvky u levého okraje jako `offscreen` a klik, combobox, záložky a další akce odmítal s „Target is not actionable: visible“. Ve všech zaznamenaných případech (fixture na macOS 26.6 a 26.7, malý ScrollView na 26.7) prodlužuje skutečný viewport rámeček jen směrem k začátku. Ořez proto na začátku povolí jen obsah, který tam scroll area sama hlásí, a za konec rámečku nepustí nic. Na macOS 15 rámeček scroll area své potomky obsahuje (ověřeno na hostovaném runneru), takže výsledek se tam nemění. Upstream opravu nevydal. K téže chybě má upstream issue 450 a cizí upstream PR 485, který na ose bez scrollbaru ořezává rámečkem rodiče; obojí je bez reakce. Náš upstream PR 758 je z větve `upstream/macos-scroll-area-content-clip-2`, otevřený 30. 11. 2026. Oprava z jeho review (seznam potomků načtený jen do rozpočtu) je ve forku samostatný commit; do upstream PR 758 ještě nešla, protože její přidání je Publikace a čeká na souhlas (oddíl Patche a upstream, bod 3). | Až upstream vydá stejnou nebo jinou opravu ořezu scroll area na macOS 26 |
| `feat: refuse coordinate pointer input that would land in another app's window` a pět navazujících oprav z review (`ee9b975`…`f2ef07b`, Lazurio/agent-desktop#12) | Pojistka cíle u vstupu na souřadnice. `mouse-click`, `mouse-move`, `mouse-wheel`, `mouse-down`, `mouse-up`, `hover --xy` a `drag --from-xy/--to-xy` berou `--app` (v MCP `app`). S ním engine pod zámkem interakce před první událostí přečte okno v každém bodě doručení. Když tam leží okno jiné aplikace, žádné okno nebo nejde poznat vlastníka, nepošle nic (`POLICY_DENIED`, `not_delivered`); když čtení vlastníka nestihne svůj čas, vrátí `TIMEOUT`, také bez doručení. Tato kontrola předem neznamená, že se okno do doručení nezmění: na macOS a Windows se okno nebo grab ukazatele mohou změnit mezi kontrolou a první událostí a událost pak dostane ono. Globální přepínač `--require-target-for-coordinates` (předaný i serverem `mcp`) dělá `--app` povinným. Vlastník okna v bodě (`ObservationOps::window_owner_at_point`): na Windows `WindowFromPoint` a `GA_ROOT`; na macOS systémový hit-test přístupnosti (`AXUIElementCopyElementAtPosition`), protože seznam oken na obrazovce má nad všemi aplikacemi celoobrazovková průchozí okna Docku a Notification Center; na Linuxu X11 (vstupní region, sestup přes `TranslateCoordinates`, XRes nebo `_NET_WM_PID`, odmítnutí při cizím aktivním grabu ukazatele). Na X11 navíc vstupní worker před pohybem na bod, stiskem a puštěním na konci tahu podrží server na svém spojení a znovu přečte vlastníka okna v bodě: u pohybu v jeho cíli, u stisku a puštění v bodě, kam plán naposledy přesunul ukazatel. U tlačítkové události navíc přečte polohu ukazatele před ní (musí být v tom bodě, jinak se nepošle) a po ní (posun během stisku hlásí jako možné doručení jinam). Teprve pak server pustí (`receiver_hold.rs`). Tato pozdější kontrola může odmítnout i ve chvíli, kdy už je část vstupu odeslaná (stisk modifikátorů u kliku s modifikátory, pohyb, nebo stisk u tahu, jehož konec mezitím zakrylo jiné okno); výsledek je pak `POLICY_DENIED` s `delivered_unverified` a držená tlačítka a klávesy engine pustí. ověření vlastníci jdou na zámku interakce (`InteractionLease::with_verified_receivers`). Na Windows kontrola popředí přijme i dětské okno, jehož `GA_ROOT` je cíl ve stejném procesu (#9). | Agent v Lazurio App táhl myší na souřadnicích a zakryté cílové aplikaci, Malování, tahy doručil Průzkumníku se soukromou složkou (#10). Lazurio App nechává vypínač Agent Desktop zapnutý, dokud ho člověk nevypne, takže agent smí pracovat i bez člověka u počítače. Upstream pojistku nemá. Ověření na skutečných plochách (Windows 11, macOS 26.6, Linux s openbox) je v popisu #12. Patch leží v `main` jako šest commitů, protože #12 byl sloučený rebase; při příštím refreshi se složí do jednoho commitu s testy. Upstream pull request ještě není připravený ani odeslaný: odeslání je Publikace a čeká na souhlas. | Až upstream vydá stejnou nebo jinou pojistku cíle pro vstup na souřadnice |
| `fix(macos): name the screen-access question when a screenshot waits for it` a dvě opravy z review (`5ab1ed6`, `6109f56`, `7664e4a`, Lazurio/agent-desktop#21), s opravou nestabilního testu (`0bd216b`, Lazurio/agent-desktop#25) | `screencapture` na macOS smí běžet nejvýš 10 s (`CAPTURE_WAIT`), nebo kratší zbytek času volání. Když do té doby nic nevyrobí, engine ho ukončí a vrátí `TIMEOUT` s vlastní zprávou a radou: macOS se nejspíš ptá člověka na přímý přístup k obrazovce, ať na dotaz odpoví a snímek zkusí znovu (`screenshot_hint.rs`). `platform_detail` drží původní zprávu o vypršení i selhání úklidu procesu. Po čistém ukončení je `disposition` `not_delivered`. Když proces ukončit nejde, zůstane původní disposition a rada řekne počkat, až `screencapture` skončí. | První snímek na Macu čekal 50 s na dotaz macOS a skončil obecnou chybou spojení (Lazurio/lazurio-app#160, Lazurio/agent-desktop#18). Agent ani člověk nevěděli proč. Upstream opravu nemá. Upstream pull request ještě není připravený ani odeslaný: odeslání je Publikace a čeká na souhlas. | Až upstream vydá stejnou nebo jinou pojmenovanou chybu pro snímek čekající na dotaz macOS |
| `feat(mcp): log a safe form of what a tool's child wrote to stderr` a dvě opravy z review (`faf4efa`, `f6664b7`, `749d390`, Lazurio/agent-desktop#22) | Server `mcp` dřív stderr podprocesu nástroje zahodil, když nástroj vrátil platnou obálku. Teď ho zapíše na svůj stderr v bezpečném tvaru, jeden řádek za řádek dítěte (`agent-desktop mcp: tool=<cesta z katalogu> …`). U řádku tracingu zapíše úroveň, nejdelší modul enginu, ve kterém cíl leží, a kódy chyb z `ErrorCode`. U panicu zapíše jen soubor workspace. Moduly a soubory pocházejí ze seznamů, které build skript balíčku (`src/mcp/diagnostics_build.rs`) vytvoří ze zdrojů enginu. Zprávy, pole spanů, jména vláken, cesty ani číslice řádku a sloupce neprojdou. Zapíše nejvýš 20 diagnostických řádků na volání a při překročení ještě jeden souhrnný řádek `more=<počet zbylých>`, celkem tedy nejvýš 21. | Lazurio App spouští server jako pomocníka Device a jeho stderr chce mít v logu aplikace (Lazurio/lazurio-app#160, #164), aniž by do logu prošlo něco z obrazovky nebo osobní údaj. Je to potřeba Lazuria; upstreamu ji nenabízíme. | Až pomocník Device bude diagnostiku brát jinou cestou, nebo až upstream přidá vlastní bezpečný výstup stderr nástrojů |

Tabulku drží commit, který patch přidává nebo mění. Každý nový patch do ní
přibude se svým upstreamovým původem, důvodem a podmínkou odchodu.

## Patche a upstream

1. Oprava enginu leží v kandidátovi jako jeden commit s testy.
2. Stejná změna jde upstreamu jako pull request do
   `vercel-labs/agent-desktop` z větve `upstream/<téma>` tohoto forku. Větev
   stojí na aktuálním upstream `main`, nese jen tu změnu a její popis sleduje
   šablonu upstreamu, bez interních odkazů Lazuria. Odeslání pull requestu
   upstreamu je Publikace a čeká na souhlas.
3. Oprava z review forku nebo upstreamu jde do obou zároveň: do patche
   v kandidátovi i do upstream větve, a popis upstream pull requestu se
   aktualizuje. Tabulka výš uvádí číslo upstream pull requestu a jeho stav.
4. Při refreshi na nové upstream vydání se patch klasifikuje (oddíl Refresh):
   `remove`, když upstream změnu vydal; `migrate` na upstreamovou opravu,
   když upstream vydal jinou; `retain` s důvodem v tabulce, když upstream
   změnu odmítl nebo ji ještě nevydal.

## Verze

`X.Y.Z-lazurio.N`: `X.Y.Z` je upstream release, na kterém `main` stojí, `N`
začíná na 1 a roste s každým vydáním nad stejnou bází; nová báze začíná znovu
od `.1`. `agent-desktop --version` vypíše `agent-desktop X.Y.Z-lazurio.N`
a stejnou verzi engine hlásí v MCP `serverInfo`.

Pozor na SemVer: `1.3.1-lazurio.1` je nižší než `1.3.1`. Aplikace Lazuria
proto engine nevybírají podle rozsahu verzí, ale pinují přesné vydání: commit
release tagu, nebo archiv podle digestu SHA-256.

## Zastoupení při schvalování vydání

Tento postup čeká na samostatné povolení a ověření. Do té doby platí
dosavadní mandáty. Zastoupení nemění oprávnění ke spuštění vydání.

Při rozhodnutí a před každým použitím souhlasu ověřte na GitHubu roli
Vlastníka Organizace, které patří repozitář. Nezávisle doložte, že účet
patří člověku. Samotný typ `User` nestačí. Při neúplných údajích zastavte.
Nový Vlastník rozhoduje až od jmenování. Po odebrání role souhlas nepoužijte.

Před aktivací v izolaci ověřte, že vydání připravené a spuštěné nezávislým
týmem může schválit jediný dostupný Vlastník. Otestujte i odmítnutí vlastní
práce a schválení po odebrání role.
V prostředí `lazurio-agent-desktop-release` ověřte účty aktuálních lidských
Vlastníků a zvlášť dosavadní technické účty. Technický účet nemůže
nahradit rozhodnutí Vlastníka. Povolte pouze větev
`main`, `prevent_self_review: true` a `can_admins_bypass: false`.
Bez doložené nezávislé technické kontroly stejného commitu vydání zastavte.
GitHubu stačí jeden schvalovatel, takže samotný zelený běh obě rozhodnutí
nedokládá.

U každého pokusu ověřte v důvěryhodném záznamu repozitář, verzi, zdrojový
SHA, ID běhu a číslo pokusu. Zjistěte, kdo vydání zadal, spustil a případně
opakoval (`actor` a `triggering_actor`), včetně lidí za účty agentů.
Rozhodnout může jeden nezávislý Vlastník. Nikdo nesmí schválit vlastní
práci ani vydání, které zadal, spustil nebo opakoval, ani jiným účtem.
Agent může schválení provést pouze na výslovný doložený pokyn tohoto
Vlastníka ke konkrétnímu vydání. Při nejasné identitě, změně revize nebo
novém pokusu bez nového ověření neschvalujte. Zachovejte všechny další
kontroly vydání.

## Vydání

Brány, které drží repozitář (nastavuje je Organization Admin; schvalovatel je
před schválením přečte zpět):

- prostředí `lazurio-agent-desktop-release` s povinnými reviewery,
  `prevent_self_review: true` (účet, který vydání spustil, ho neschválí)
  a nasazením jen z větve `main`:
  `gh api repos/Lazurio/agent-desktop/environments/lazurio-agent-desktop-release`;
- immutable releases zapnuté:
  `gh api repos/Lazurio/agent-desktop/immutable-releases` → `"enabled": true`
  (token workflow nastavení číst neumí, proto ho workflow dokazuje až na
  publikovaném vydání);
- ruleset „Protect Lazurio release tags“: `refs/tags/v*-lazurio.*` nejde
  přepsat ani smazat;
- ruleset pro `main`: bez smazání a bez force push, s výjimkou jen pro
  Organization Admina, který tak smí `main` nahradit podle modelu výše.

1. `main` je kandidát po review a zeleném CI. Brána CI jsou joby vydávaných
   cílů (oddíl CI níž). Test, který padá kvůli prostředí runneru, dostane
   deterministickou opravu jako patch v tabulce výše; brána se kvůli němu
   nevynechává.
2. Vydání spouští jeden účet a schvaluje jiný, protože prostředí má
   `prevent_self_review`. Kdo je reviewer, určuje nastavení prostředí, které
   schvalovatel přečte zpět. Do issue tohoto repozitáře, ke kterému vydání
   patří, napiš nejdřív spouštějícím účtem komentář, který začíná
   `Release dispatch request:` a obsahuje přesný příkaz s doslovnými
   hodnotami (ne proměnnými shellu), a ten pak beze změny spusť:

   ```text
   Release dispatch request:
   gh workflow run lazurio-release.yml --repo Lazurio/agent-desktop --ref main -f version=<verze shodná s Cargo.toml> -f source_sha=<40 znaků špičky main> -f upstream_tag=<vX.Y.Z> -f upstream_sha=<40 znaků commitu upstream tagu>
   ```
3. Workflow odmítne spuštění, které neběží z `refs/heads/main` přesně na
   `source_sha`, ověří, že zdroj je špička `main`, leží nad upstream tagem jen
   lineárními commity Lazuria a nese verzi, sestaví tři vydávané cíle, zabalí
   pro každý archiv a rozbalený archiv zkontroluje (verze vydání, na macOS
   nalezení pomocné binárky, oddíl Vydávané cíle) a čeká na schválení prostředí
   `lazurio-agent-desktop-release`. Schvalovatel běh schválí, jen když
   workflow je `lazurio-release.yml`, spustil ho účet, který napsal žádost,
   `head_sha` je špička `main`, všechny dokončené úlohy jsou zelené a vstupy
   zalogované úlohou „Verify source and version“ se do jednoho rovnají
   nejnovějšímu komentáři `Release dispatch request:` tohoto účtu, napsanému
   před spuštěním běhu. Rozdíl ve vstupech, jiný commit nebo selhaná úloha
   znamenají odmítnutí s důvodem. Komentář rozhodnutí začíná
   `Run <id> attempt <n>:`. Odmítnutý běh se neopakuje.
4. Po schválení workflow znovu ověří spuštění a špičku `main`, zapíše
   `SHA256SUMS`, atestuje všechny archivy, publikuje release
   `vX.Y.Z-lazurio.N` s tagem na `source_sha` a ověří, že je immutable a tag
   míří na `source_sha`; jinak běh selže.

Ověření archivu:

```sh
gh attestation verify agent-desktop-v1.3.1-lazurio.1-aarch64-apple-darwin.tar.gz \
  --repo Lazurio/agent-desktop \
  --signer-workflow Lazurio/agent-desktop/.github/workflows/lazurio-release.yml \
  --source-digest <source_sha>
```

Aplikace pak pinují commit release tagu (utilita dnes staví engine ze zdroje
na pinnutém commitu), nebo přiložené archivy podle digestu SHA-256; pohyblivý
`main` nepinuje nic. Binárky v aplikaci podepisuje až aplikace svou identitou.

## CI ve forku

- Upstreamové CI běží na pull requestech, na `main` a i na větvích
  `candidate/**`, takže kandidát distribuce je otestovaný dřív, než nahradí
  `main`.
- Brána jsou joby vydávaných cílů a joby nezávislé na platformě: `Format`,
  `Docs build`, `Rust 1.89 MSRV`, `Test` (macOS), `Test (Windows)` a `FFI
  Panic Guard` pro tři vydávané cíle.
- Joby `Test` a `Test (Windows)` navíc zabalí archiv vydání pro cíl runneru
  a zkontrolují ho stejně jako workflow vydání (oddíl Vydávané cíle).
- `Native desktop E2E` (`native-e2e.yml`) běží jen na self-hosted runneru
  s popisky `self-hosted`, `macOS` a `agent-desktop-e2e`. Fork ani Organizace
  takový runner nemají, takže na GitHubu neběží. Upstream před mergem
  vyžaduje headed E2E na macOS proti několika skutečným aplikacím
  (`CONTRIBUTING.md`, `AGENTS.md`). Kandidát s patchem, který mění chování na
  macOS, ho proto potřebuje z vyhrazeného Macu
  (`AGENT_DESKTOP_E2E_EXCLUSIVE=1 bash tests/e2e/run.sh` na přesném headu)
  a výsledek patří do jeho pull requestu.
- Ostatní workflow upstreamu bránou nejsou. `Release Dry Run` (zkouška
  upstreamového vydání pro šest cílů) se spustí na pull requestu, který mění
  jeho cesty, a `CodeQL` se `Supply Chain` mají ve forku stav
  `disabled_fork`.
- GitHub ve forku workflows po čase sám vypíná („Workflows on this fork have
  been disabled“). Bez zapnutých Actions neběží žádná brána; zapíná je
  Organization Admin na stránce Actions repozitáře.

## Refresh na nové upstream vydání

1. Kandidát začíná na přesném upstream release tagu, nikdy na pohyblivém
   upstream `main`, ve větvi `candidate/vX.Y.Z-lazurio.1`.
2. Každý patch se znovu klasifikuje `remove` (upstream ho vydal), `retain`
   nebo `migrate`; starý `main` se do kandidáta nemerguje.
3. Verze `X.Y.Z-lazurio.1` nové báze, pull request kandidáta se schválením
   přesného headu a zeleným CI.
4. Starý `main` musí držet release tag; pak nahrazení `main` přesným
   `--force-with-lease` a samostatné vydání.
