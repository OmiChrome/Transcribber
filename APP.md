# Transcribber – Spezifikation

## Zweck und Geltung

Diese Datei hält die gemeinsam festgelegten Vorgaben für die Diktier-App Transcribber
fest: was die App erreichen soll, welche Grundsatzentscheidungen gelten und wie
Agenten daran arbeiten. Sie ist die verbindliche Grundlage für alle Arbeiten an
Transcribber.

Alle am Projekt arbeitenden Agenten lesen diese Datei vor Projektarbeiten und richten
ihre Arbeit an den für die jeweilige Aufgabe relevanten Vorgaben aus. Die `AGENTS.md`
und die `CLAUDE.md` verweisen auf diese gemeinsame Grundlage.

Neue Vorgaben werden hier schrittweise ergänzt. Vom Projektverantwortlichen
formulierte Punkte werden in seinem Wortlaut festgehalten. Projektverantwortlicher
ist der Inhaber des Repositorys; die Entscheidungen zu Transcribber trifft der
Projektverantwortliche. Agenten passen diese Datei nicht selbstständig an ihre
Umsetzung an. Widerspricht eine Aufgabe dieser Datei, benenne den Widerspruch und
hole die Entscheidung ein.

Punkte mit dem Zusatz *(Vorschlag)* hat ein Agent formuliert; sie gelten erst, wenn
der Projektverantwortliche sie bestätigt hat. Bis dahin baut kein Agent auf ihnen
auf, ohne das im Arbeitsbericht zu nennen. Die erste Fassung entstand am 03.12.2026
parallel zum ersten Bau; viele technische Entscheidungen hat der bauende Agent
getroffen und sind deshalb als Vorschlag markiert.

## Richtig tippen, nichts behaupten

Transcribber tippt Text in das Fenster, in dem der Projektverantwortliche gerade
arbeitet, auch in Terminals, und kann danach Enter auslösen. Ein Fehler schickt dort
falschen Text ab oder führt einen Befehl aus; zudem stützt sich die App auf nicht
dokumentierte Schnittstellen. Der Projektverantwortliche am 03.12.2026: „Und am
Ende der gesamte Code, deswegen mach keine Fehler, wird von einem Menschen
reviewed.“ Diese Regel steht über allen anderen Vorgaben dieser Datei. Name und
Zuschnitt der Regel sind ein *(Vorschlag)*.

- Die App tippt ausschließlich transkribierten Text, nie über die Zwischenablage, und
  löst Enter nur aus, wenn die Einstellung „Enter nach dem Abschicken“ eingeschaltet
  ist. *(Vorschlag)* Nur wenn die Einstellung „In die Zwischenablage kopieren“
  eingeschaltet ist, legt sie am Ende des Diktats zusätzlich den ganzen Text in die
  Zwischenablage.
- Text landet nur in dem Fenster, für das er gedacht ist; wie die App das sicherstellt,
  ist offen: [OFFEN: Soll die App das Zielfenster beim Start merken und das Tippen
  anhalten, wenn der Fokus wechselt?]
- Angaben über die App, die Schnittstellen, Versionen und Messergebnisse stammen
  ausschließlich aus dieser Datei, aus ausdrücklicher Angabe des
  Projektverantwortlichen oder aus einer gespeicherten, benannten Quelle. Erfinde
  keine Namen, Zahlen, Endpunkte, Nachrichtenformate, Versionen oder Ergebnisse,
  auch nicht als „realistischen Platzhalter“.
- Fehlt eine Angabe, steht ein deutlich sichtbarer Platzhalter in der Form
  `[OFFEN: …]`, und der Punkt kommt in die Liste „Offene Punkte“.
- Gemessenes und Gedeutetes bleiben getrennt. Eine Deutung wird als solche
  gekennzeichnet, mit dem, der sie getroffen hat.
- Was nicht geprüft wurde, wird als ungeprüft gemeldet; Übersprungenes als
  übersprungen. Ermittle Versionen, Zustände und Ergebnisse, statt sie anzunehmen.
- Aussagen über Adresse, Nachrichtenformat oder Verhalten einer Transkriptionsroute
  gelten nur mit Prüfdatum und Beleg unter `docs/research/`. Weicht eine Route
  vom belegten Verhalten ab, wird erst neu geprüft und belegt, dann umgesetzt.
- Aussagen zur Leistung (Verzögerung bis zum Tippen, Speicherbedarf, Startzeit) sind
  gemessen und nennen den Messweg.

## Produktvision

### Im Wortlaut

Der Projektverantwortliche am 03.12.2026 (diktiert und maschinell transkribiert):

> „Und zwar ist das einfach nur eine Transcribing-Software. Diese Software ist super
> simpel, ist dauerhaft aktiv, sollte unten im Windows-Trace [Tray] aktiv sein und
> auch einkonfigurierbar sein, beziehungsweise mit einer öffnungsfähigen Anwendung,
> die in dem Moment aufgeht, um nochmal Settings und so weiter zu treffen.“

> „Das heißt, ich drücke einen Knopf, sie startet die Transcription, ich drücke
> einen Knopf, dann schickt er es ab, so mäßig. Und dass man zum Beispiel noch einen
> Flow einstellen kann, wenn ich es abschicke, dass dann zusätzlich noch zum Beispiel
> Enter ausgeführt wird, um wirklich die Nachricht auch abzusenden.“

> „Das Ganze geht darum, zum Beispiel um in Terminals direkt reinzuklicken, um
> irgendwo reinzuklicken, wo direkt Text gepastet werden kann. Und der Text wird
> quasi live mitgepastet, beziehungsweise wenn man das Ganze abschickt oder falls
> eine Live-Transcription möglich ist, auch das Ganze live. Dass man auch quasi
> mitlesen kann, so wie es auch bei Claude Code der Fall ist.“

„Windows-Trace“ ist als Infobereich der Windows-Taskleiste (Tray) verstanden.
Erfolg heißt: Ein Tastendruck startet das Diktat, ein zweiter beendet es, und der Text
steht ohne weiteren Handgriff im Fenster, in dem gerade gearbeitet wird, auch im
Terminal; fertige Sätze erscheinen schon während des Sprechens.

### Kernablauf

1. Transcribber läuft dauerhaft im Hintergrund und ist als Symbol im Infobereich
   sichtbar. Über das Symbol öffnet sich das Einstellungsfenster.
2. Der Projektverantwortliche klickt in das Zielfenster, etwa ein Terminal.
3. Der Hotkey startet die Aufnahme; das Overlay erscheint unten mittig.
4. Das Overlay zeigt den erkannten Text live. Auf der Route Claude Code wird der Text
   bei eingeschaltetem „Beim Sprechen tippen“ Wort für Wort und leicht verzögert in das
   Fenster mit dem Fokus getippt; ändert Claude ein schon getipptes Wort nachträglich,
   löscht die App es per Rücktaste und tippt es neu. Auf der Route Codex wird jeder
   Abschnitt getippt, sobald er final ist. Ursprünglich galt die Antwort des
   Projektverantwortlichen vom 03.12.2026: „Finale Sätze live tippen“, ohne Korrekturen
   per Rücktaste; am 05.12.2026 hat er das abgelöst (siehe „Live-Text“).
5. Ein zweiter Druck auf den Hotkey beendet die Aufnahme, finalisiert, tippt den Rest
   und löst, wenn eingestellt, Enter aus.

### Rahmen

- **Zielgruppe:** Der Projektverantwortliche selbst. Im Wortlaut: „wir möchten hier
  so schnellstmöglich wie es geht ein kleines internes Produkt bauen, beziehungsweise
  nicht Produkt, eine Software, die mir quasi unter die Arme greift.“
- **Plattform und Vertrieb:** Windows. Seit dem 13.12.2026 öffentlich auf GitHub als
  inoffizielles Forschungsprojekt unter Apache-2.0, ohne Store. Ein Installer ist
  nicht konfiguriert (`"bundle": { "active": false }` in
  `src-tauri/tauri.conf.json`); genutzt wird die Programmdatei aus dem
  Release-Build. Unterstützt wird nur Windows 11, weil die abgerundeten Fensterecken
  Windows 11 voraussetzen. *(Vorschlag)*
- **Sprachen:** Die Oberfläche ist deutsch. *(Vorschlag)* Die Diktiersprache ist
  einstellbar; [OFFEN: Standard-Diktiersprache, vorgeschlagen Deutsch].
- **Netz:** Beide Transkriptionsrouten brauchen eine Internetverbindung. Im
  Wortlaut: „Wie gesagt, wir möchten diese beiden Routen nutzen aus dem Internet.“
- **Zeitrahmen der ersten Fassung:** „du hast jetzt 45 Minuten Zeit, das Ganze zu
  implementieren, bis du fertig sein musst.“

### Prinzipien

Die Prinzipien stehen in ihrer Rangfolge. Widersprechen sich zwei, entscheidet das
höhere. Rangfolge und Wortlaut sind ein *(Vorschlag)*.

1. **Der Arbeitsfluss bleibt beim Nutzer:** Die App drängt sich nie zwischen den
   Projektverantwortlichen und das Fenster, in dem er arbeitet. Deshalb nimmt das
   Overlay nie den Fokus, und Text wird per Unicode-Tippen eingegeben. Deshalb
   nicht: Einfügen über die Zwischenablage, Fenster, die sich in den Vordergrund
   schieben. Korrekturen per Rücktaste im Zielfenster gibt es nur in einem Fall, den
   der Projektverantwortliche am 05.12.2026 gewählt hat (siehe „Live-Text“): Beim
   Wort-für-Wort-Tippen auf der Route Claude Code löscht die App Text, den sie im
   selben Diktat selbst getippt hat und den Claude geändert hat, und tippt ihn neu.
   Sie löscht nie anderen Text und nie, solange eine Zusatztaste gedrückt ist.
2. **Schnell im heißen Pfad:** Im Wortlaut: „Sie soll so schnell wie möglich in der
   Performance laufen“. Deshalb läuft alles vom Hotkey über Aufnahme und Netz bis
   zum Tippen in Rust, und das Einstellungsfenster wird erst erzeugt, wenn es
   geöffnet wird, und beim Schließen wieder freigegeben (umgesetzt am 03.12.2026
   in `src-tauri/src/main.rs`, `show_settings`). Deshalb nicht: Frontend-Framework,
   npm-Build-Schritt, Hintergrundarbeit ohne Aufgabe.
3. **Einfach und prüfbar:** „Diese Software ist super simpel“, und ein Mensch prüft
   den gesamten Code. Deshalb wenige, kleine Module mit klaren Namen und neue
   Abhängigkeiten nur mit Grund. Deshalb nicht: Plugin-Systeme, Nachbearbeitung des
   Textes durch ein Sprachmodell, Funktionen ohne Auftrag.
4. **Eigenständig gestaltet statt generisch:** „es soll so klein und schnell wie
   moglich sein und geil aussehen“. Deshalb gelten die Regeln im Abschnitt
   „Gestaltung“. Deshalb nicht: Gestaltungsmuster, die nach generischer KI-Oberfläche
   aussehen.

Jedes neue Feature nennt vor der Umsetzung das Prinzip, dem es dient. Dient es
keinem, wird es nicht umgesetzt oder zurückgestellt.

### Abgrenzung

- **Kein Produkt für Dritte:** Transcribber ist ein internes Werkzeug des
  Projektverantwortlichen; es gibt keine Konten, keine Abrechnung und keine
  Verteilung an andere.
- **Keine eigene Anmeldung:** Die App nutzt die vorhandenen Anmeldungen von Claude
  Code und Codex und speichert keine eigenen Schlüssel. *(Vorschlag)*
- **Keine lokale Spracherkennung:** Der Projektverantwortliche will die beiden
  Routen aus dem Internet nutzen.
- **Ablage von Diktaten nur über „Aufnahmen behalten“:** Die App legt Audio (WAV)
  und erkannten Text (TXT) nur nach der Einstellung „Aufnahmen behalten“ lokal ab,
  standardmäßig die letzten 5 Diktate, und löscht ältere automatisch; davon wird nichts
  gesendet (siehe „Aufnahmen behalten“ unter „Feste Projektentscheidungen“).
  *(Vorschlag)*
- **Kein anderes Betriebssystem:** Nur Windows. *(Vorschlag)*

## Feste Projektentscheidungen

Die folgenden Grundsatzentscheidungen bilden den festen Rahmen für Transcribber. Sie
gelten für jede Aufgabe und werden nur auf ausdrückliche Entscheidung des
Projektverantwortlichen geändert. Stößt eine Aufgabe an eine dieser Grenzen,
benenne den Konflikt und hole die Entscheidung ein. Umgehe eine Festlegung nicht
stillschweigend, schwäche sie nicht ab und ersetze sie nicht durch eine
Ausweichlösung, die ihren Zweck aushebelt.

- **Sprache und Laufzeit:** Rust. Im Wortlaut: „Hierbei möchten wir so schnell wie
  möglich agieren, das heißt, es soll eine Rust-Anwendung werden.“
- **Oberfläche:** Auf die Frage nach Tauri 2, egui oder Slint antwortete der
  Projektverantwortliche: „es soll so klein und schnell wie moglich sein und geil
  aussehen“. Daraus gewählt: Tauri 2 mit reinem HTML, CSS und JavaScript ohne
  Frontend-Framework und ohne npm-Build-Schritt, WebView2 aus dem System, deckendes
  Fenster ohne Unschärfe des Systems und eigene Titelleiste. Die Oberflächendateien
  liegen in `ui/`. *(Vorschlag)*
- **Bedienung:** Symbol im Infobereich, ein Einstellungsfenster, das bei Bedarf
  aufgeht, und ein Overlay während des Diktats, wie im Wortlaut der Produktvision.
  Overlay-Position: „Unten mittig“ (03.12.2026); laut Beschreibung der gewählten
  Option eine schmale Glas-Pille über der Taskleiste auf dem Monitor des aktiven
  Fensters, die nie den Fokus nimmt.
- **Hotkey:** Ein globaler Hotkey als „An-Aus-Toggle-Button“ (Wortlaut), in den
  Einstellungen änderbar. Standard ist Strg+Umschalt+Leertaste, umgesetzt mit
  `tauri-plugin-global-shortcut`. Vor dem Tippen wartet die App, bis alle
  Zusatztasten losgelassen sind. *(Vorschlag)* Dazu kommt ein zweiter, optionaler
  Hotkey für ein zweites Mikrofon, im Wortlaut am 05.12.2026: „Dann möchten wir noch
  einbauen, dass man zum Beispiel eine zweite Taste festlegen kann, die auf einem
  anderen Mikrofon hört, um Transcription zu starten, dass man zwar 2 Tasten hat, für
  entweder halt das eine Mikrofon oder das andere Mikrofon, was hört in dem Moment, als
  Audioquelle.“ Auf die Rückfrage gewählt: Nur das Mikrofon unterscheidet sich; Route,
  Sprache und Schalter gelten für beide Tasten. Standardmäßig ist die zweite Taste
  nicht belegt.
- **Transkriptionsrouten:** Zwei Routen, Claude Code und Codex, wie im Abschnitt
  „Transkriptionsrouten“ beschrieben. Im Wortlaut: „In den Einstellungen sollte man
  einstellen können, welche Schnittstelle in dem Moment aktiv ist und genutzt wird.“
- **Mikrofon:** In den Einstellungen wählbar. Im Wortlaut: „Man sollte einstellen
  können, welches Mikrofon davon genutzt wird“. Aufgenommen wird mit `cpal` über
  WASAPI und auf 16 kHz Mono PCM16 umgerechnet. *(Vorschlag)* Für den zweiten Hotkey ist ein eigenes Mikrofon wählbar
  (05.12.2026, siehe „Hotkey“).
- **Texteingabe:** „Unicode-Tippen“ (03.12.2026); laut Beschreibung der gewählten
  Option `SendInput` mit `KEYEVENTF_UNICODE`, die Zwischenablage bleibt
  unberührt, und es soll in Terminals funktionieren. Ob es das tut, ist am 03.12.2026
  ungeprüft; den Nachweis verlangt Punkt 9 in „Fertig heißt fertig“.
- **Live-Text:** Im Wortlaut des Projektverantwortlichen am 05.12.2026: „wir möchten
  hingehen können und das auch zum Beispiel bei so einem Claude Code, Transcription, das
  Ganze live quasi gepastet wird in das Terminal oder sonstiges“ und „natürlich kann
  unten dieser Satz gerne weiter dort stehen, aber man kann auch wirklich eigentlich das
  Ganze live reinpasten, weil ich glaube, oder zumindest so leicht verzögert, weil ich
  glaube, Claude korrigiert gar nicht so viel nach.“ Auf die Rückfrage gewählt: Ändert
  Claude ein schon getipptes Wort, korrigiert die App es per Rücktaste; das
  Wort-für-Wort-Tippen ersetzt auf der Route Claude Code das satzweise Tippen der
  Einstellung „Beim Sprechen tippen“; die Route Codex bleibt satzweise, weil sie keine
  Zwischenstände liefert. Wie stark Claude nachkorrigiert und welche Verzögerung daraus
  folgt, ist am 05.12.2026 gemessen und in `docs/research/2026-12-05-claude-live-transcript.md` belegt. Vorher galt „Finale Sätze
  live tippen“ (03.12.2026).
- **Enter nach dem Abschicken:** Als Einstellung, im Wortlaut der Produktvision
  verlangt; standardmäßig aus. *(Vorschlag)*
- **Zwischenablage:** Im Wortlaut des Projektverantwortlichen am 05.12.2026: „Da
  sollte man am besten noch einen Schalter anschalten können, ob es gleichzeitig auch
  in die Zwischenablage oder so kopiert werden können soll“ und „Ganz am Ende erst.
  Also das ist quasi so eine zusätzliche Einstellung, die man quasi anmachen kann, ob
  es halt quasi in die Zwischenablage kopiert werden darf.“ Daraus: die Einstellung
  „In die Zwischenablage kopieren“, standardmäßig aus. Ist sie an, legt die App nach
  dem Diktat den ganzen erkannten Text einmal in die Zwischenablage, zusätzlich zum
  Tippen; eingefügt wird darüber nie. Windows kann den Text dann im Verlauf der
  Zwischenablage behalten.
- **Aufnahmen behalten:** Wunsch des Projektverantwortlichen am 13.12.2026, im
  Wortlaut: „Dann bau doch mal in die App rein, dass man, was weiß ich, die letzten 1,
  5, 10 oder 20 Aufnahmen speichern kann, halt einstellen kannst, dass sie als
  WAV-Datei oder so abgelegt werden irgendwo.“ Seine Wahl dazu: ein fester Ordner mit
  der Schaltfläche „Ordner öffnen“, standardmäßig die letzten 5, und beim Verkleinern
  oder Ausschalten wird nichts gelöscht. Ein Mitentwickler hatte am selben Tag
  dasselbe gebaut (Pull Request #3), im Wortlaut: „Bitte stell das ein, dass bitte die
  letzten 20 Aufnahmen immer gespeichert werden. Aufnahmen, die älter sind als die
  letzten 20, bitte löschen, damit nicht so viel auf meinem PC an Müll rumliegt.“ Der
  Projektverantwortliche ließ beides zusammenführen: „führe das mal zusammen er hatte
  das auch gemacht nutze von beiden das beste und bau es noch besser dadurch!“, mit
  der Umsetzung des Mitentwicklers als Grundlage und der Auswahl des Projektverantwortlichen. Daraus: die Einstellung „Aufnahmen
  behalten“ mit Aus, 1, 5, 10 oder 20, standardmäßig 5. Ist sie nicht aus, schreibt die
  App das Audio jedes Diktats schon während der Aufnahme als WAV (16 kHz Mono PCM16,
  dieselben Samples wie die Routen) und schließt die Datei ab, sobald die Aufnahme
  endet. Den ganzen erkannten Text, also den Text, den „In die Zwischenablage kopieren“
  kopieren würde, legt sie als UTF-8-TXT daneben ab, sobald die Erkennung abgeschlossen
  ist, auch nach einem Fehler der Route. Ein Diktat ohne erkannten Text bekommt keine
  TXT-Datei; ist es zudem kürzer als eine halbe Sekunde, bleibt keine Datei von ihm.
  Beide Dateien tragen als Namen die lokale Startzeit (Druck auf den Hotkey)
  `JJJJ-MM-TT_HH-MM-SS` (bei gleichem Namen mit `-2`, `-3` und so weiter) und liegen
  in `%LOCALAPPDATA%\local.transcribber.app\recordings`. Es bleiben die neuesten
  Diktate in der gewählten Zahl, das laufende eingeschlossen; ältere löscht die App,
  andere Dateien im Ordner nie. Verkleinern oder Ausschalten löscht nichts; die ältesten
  gehen erst, wenn ein neues Diktat abgelegt wird. Eine Aufnahme, die ein Absturz
  unterbrochen hat, repariert die App beim nächsten Start, damit sie bis zum Ende
  abspielbar ist. Lässt sich eine Aufnahme nicht speichern, zeigt das Overlay am Ende
  des Diktats „Aufnahme nicht gespeichert“. Der Probelauf (`--dry-run`) schreibt,
  löscht und repariert nichts. Nichts davon wird gesendet. *(Vorschlag: Ordner unter
  `%LOCALAPPDATA%`, Reparatur nach einem Absturz, Probelauf)*
- **Datenhaltung:** Einstellungen als JSON unter
  `%APPDATA%\local.transcribber.app\settings.json`; der Ordnername folgt dem
  `identifier` aus `src-tauri/tauri.conf.json`. *(Vorschlag)*
- **Versionsverwaltung:** Der Projektordner ist am 03.12.2026 noch kein
  Git-Repository; eine `.gitignore` liegt bereit. Vorgesehen ist Git mit dem
  Hauptzweig `main` in einem privaten Repository *(Vorschlag)*; [OFFEN: Git-Repository
  anlegen, Name und Sichtbarkeit]. Sobald es besteht, gilt: `main` baut immer.
  Agenten committen abgeschlossene und geprüfte Arbeitsschritte in kleinen Commits
  mit dem angemeldeten Konto, melden sich nicht als anderer Benutzer an und
  verändern keine Zugangsdaten. Unfertiges oder Ungeprüftes kommt nicht auf `main`.
- **Bauen bei der ersten Nutzung:** Stufen und Werkzeuge entstehen, wenn sie zum
  ersten Mal wirklich gebraucht werden, nicht auf Vorrat.

Festgelegt vom Projektverantwortlichen am 03.12.2026 sind Rust, Infobereich mit
Einstellungsfenster, Toggle-Hotkey, die beiden Routen, die Mikrofonwahl,
Unicode-Tippen, finale Sätze live und das Overlay unten mittig; alle übrigen
Entscheidungen und Regeln sind als Vorschlag markiert. Aufgelöst waren an diesem Tag tauri 2.13.0,
tauri-plugin-global-shortcut 2.4.1, cpal 0.15.3, tokio 1.54.1, tokio-tungstenite
0.24.0 und reqwest 0.12.28, gelesen aus `src-tauri/Cargo.lock`; die Rust-Werkzeuge
waren rustc 1.92.0 und cargo 1.92.0 (`rustc --version`, `cargo --version`).

## Architektur und Datenfluss

Die Tabelle legt Zuständigkeiten fest, nicht Dateinamen; die Module in
`src-tauri/src/` folgen ihr. Am 03.12.2026 entsteht der Code gerade; die Tabelle ist
die Vorgabe, nicht eine Beschreibung des Bestands. *(Vorschlag)*

| Baustein | Zuständigkeit |
| --- | --- |
| Infobereich und Hotkey | Symbol, Menü, globaler Hotkey, Start und Stopp des Diktats |
| Aufnahme | Mikrofon über `cpal`, Umrechnung auf 16 kHz Mono PCM16 |
| Route Claude Code | Streaming über WebSocket, liefert vorläufigen und finalen Text |
| Route Codex | Abschnitte an Sprechpausen schneiden, je Abschnitt eine Anfrage, Ergebnisse in Reihenfolge |
| Satzpuffer | Sammelt Ereignisse beider Routen; hält fest, welcher Text im Fenster stehen soll und welcher schon getippt ist. Finale Abschnitte gibt er genau einmal frei, beim Wort-für-Wort-Tippen auf der Route Claude Code auch den vorläufigen Text; ändert sich schon Getipptes, gibt er Rücktasten bis zur ersten Abweichung und den neuen Rest frei |
| Tippen | Wartet auf losgelassene Zusatztasten, tippt per `SendInput`, löscht per Rücktaste, optional Enter |
| Overlay | Zeigt Zustand und Live-Text, ohne Fokus |
| Einstellungen | Laden, Prüfen und Speichern der JSON-Datei, Einstellungsfenster |
| Aufnahmeablage | Nur bei „Aufnahmen behalten“: schreibt je Diktat das Audio (WAV) während der Aufnahme und den erkannten Text (TXT) nach der Erkennung, löscht Diktate über die gewählte Zahl hinaus, repariert beim Start Aufnahmen, die ein Absturz unterbrochen hat |
| Anmeldung | Liest die Tokens der CLI-Anmeldungen nur lesend |

Ablauf eines Diktats:

1. Hotkey gedrückt: Die Anmeldung der gewählten Route wird gelesen; fehlt sie oder
   ist sie abgelaufen, zeigt das Overlay eine Meldung, und es wird nichts
   aufgenommen.
2. Die Aufnahme liefert Audioblöcke an die Route; die Route liefert vorläufigen und
   finalen Text an den Satzpuffer.
3. Der Satzpuffer gibt vorläufigen Text an das Overlay. An das Tippen gibt er auf der
   Route Codex finale Abschnitte, auf der Route Claude Code bei eingeschaltetem „Beim
   Sprechen tippen“ den vorläufigen Text Wort für Wort samt Korrekturen per Rücktaste.
4. Hotkey erneut gedrückt: Die Aufnahme endet, die Route finalisiert, der Rest wird
   getippt; weicht der finale Text vom schon Getippten ab, wird er per Rücktaste
   angeglichen. Danach optional Enter. Ist „Aufnahmen behalten“ nicht aus,
   schließt die Aufnahmeablage mit dem Ende der Aufnahme die WAV-Datei ab, die sie
   während der Aufnahme geschrieben hat, und legt den ganzen erkannten Text ab,
   sobald die Route fertig ist, noch bevor der Rest getippt wird.

Getippt wird in das Fenster, das im Moment des Tippens den Fokus hat; das ist eine
Eigenschaft von `SendInput`. Ob die App das Zielfenster festhält, ist offen (siehe
Leitregel). Audio geht nur an die gewählte
Route; weitere Netzverbindungen baut die App nicht auf. *(Vorschlag)*

## Transkriptionsrouten

Beide Routen sind nicht dokumentierte, private Schnittstellen der Abos des
Projektverantwortlichen. Sie können sich ohne Ankündigung ändern. Die Einzelheiten
mit Belegen stehen in `docs/research/2026-12-03-transcription-endpoints.md`; diese
Datei ist für Protokolldetails maßgeblich, dieser Abschnitt hält nur fest, was die
App daraus macht.

### Route Claude Code

Im Wortlaut: „Das gleiche gilt auch für Claude Code. Claude Code bietet auch so eine
Schnittstelle an, die wir auch sonst usen können.“ Claude Code 2.1.336 enthält einen
Sprachmodus, der über eine WebSocket-Verbindung zu `api.anthropic.com` streamt. Die
App nutzt dieselbe Verbindung: Audio geht fortlaufend als PCM16, der Server antwortet
mit vorläufigem Text, Text und Endpunkten (`TranscriptEndpoint`); der Text vor einem
Endpunkt gilt als final. Gemessen am 05.12.2026 mit synthetischer Sprache, 20 Läufe
(`docs/research/2026-12-05-claude-live-transcript.md`): Während des Sprechens kam kein Endpunkt, auch nicht bei Pausen von 1,8 s;
die Annahme vom 03.12.2026, der Server setze Endpunkte an Sprechpausen, hat sich damit
nicht bestätigt. Der vorläufige Text wuchs nur Wort für Wort, im Median 716 ms nach dem
gesprochenen Wort. Erst nach dem Stopp kamen eine Überarbeitung des ganzen Diktats, die
in 5 von 10 Proben frühere Wörter änderte, und ein einziger Endpunkt. Deshalb tippt die
App auf dieser Route den vorläufigen Text Wort für Wort und gleicht die Überarbeitung
per Rücktaste an (siehe „Live-Text“). Echte Sprache kann sich anders verhalten; das
ist ungeprüft. Das ist echte Live-Transkription und deshalb die vorgeschlagene
Standardroute. *(Vorschlag)*

### Route Codex

Im Wortlaut: „Und zwar die Transcription-Route möchten wir einerseits von Codex
benutzen, möchten auch mal überprüfen, ob wir hier nicht eine Live-Transcription
bekommen können, so wie auch Codex es selbst anbietet. Die müsste unter
OpenAI/Backend-API sein, unter Codex ist diese erreichbar und kann Transcription
durchführen.“ Die Route nutzt `https://chatgpt.com/backend-api/transcribe`: eine
Anfrage mit einer WAV-Datei, eine Antwort mit Text. Für Live-Transkription enthält
die Codex CLI laut Zeichenfolgen im Programm eine WebRTC-Sitzung; ihr Aufbau wurde
nicht geprüft. Sie wird nicht genutzt, weil sie für den Umfang zu schwer ist.
Stattdessen schneidet die App das Audio an Sprechpausen
(energiebasiert) und transkribiert jeden Abschnitt in Reihenfolge, sodass finale
Sätze schon während des Diktats erscheinen. *(Vorschlag)*

Der Server legte beim Test das hochgeladene Audio als Asset mit 30 Tagen
Aufbewahrung ab (`"asset_ttl": "30d"`); wofür der Server es nutzt, ist ungeprüft.
Die Einstellungen weisen bei dieser Route darauf hin. *(Vorschlag)*

### Anmeldung über die vorhandenen CLI-Logins

Die App hat keine eigene Anmeldung. Sie liest die Tokens nur lesend aus
`~/.claude/.credentials.json` (Claude Code) und `~/.codex/auth.json` (Codex). Sie
schreibt und erneuert diese Dateien nie; ist ein Token abgelaufen, meldet sie:
„Claude Code bzw. Codex einmal öffnen, um die Anmeldung zu erneuern“. Tokens
erscheinen nie in Logs, Meldungen oder Dateien der App. *(Vorschlag)* Für Claude Code
steht der Ablauf in `expiresAt`; für Codex ist kein Ablauffeld belegt, [OFFEN: Wie
erkennt die App ein abgelaufenes Codex-Token, etwa an der Antwort 401?].

Bis Version 0.5.0 schickte die App die Kennungen der offiziellen Programme
(`User-Agent` und `x-app` von Claude Code, `originator` von Codex) und gab sich
damit gegenüber beiden Diensten als deren eigenes Programm aus. Eine Live-Probe am
13.12.2026 zeigte, dass beide Routen auch mit eigener Kennung antworten
(`docs/research/2026-12-13-client-identity-headers.md`). Seit 0.5.1 sendet die App
`User-Agent: transcribber/<Version>`, kein `x-app` und auf der Codex-Route
`originator: transcribber`. Ob die Nutzung erlaubt ist und ob sie das Abo gefährdet,
gehört weiter zur offenen Frage der Nutzungsbedingungen.

### Grundlage und Einordnung

Geprüft am 03.12.2026: die lokal installierten Programme Claude Code 2.1.336
(`claude --version`) und Codex CLI 0.173.0 (`codex --version`) sowie Live-Proben
beider Routen mit einer synthetischen englischen Sprachdatei, durchgeführt vom
bauenden Agenten. Die ausführliche Recherche liegt unter
`docs/research/2026-12-03-transcription-endpoints.md`. Nicht behauptet wird, dass
die Schnittstellen offiziell dokumentiert, stabil oder nach den Nutzungsbedingungen
von Anthropic und OpenAI außerhalb ihrer eigenen Programme erlaubt sind; [OFFEN:
Nutzungsbedingungen von Anthropic und OpenAI für diese Nutzung prüfen und
entscheiden].

## Gestaltung

Im Wortlaut des Projektverantwortlichen am 05.12.2026 (diktiert und maschinell
transkribiert; „Cloud“ steht für Claude, „Whisper Flow“ für Wispr Flow):

> „So, wir möchten jetzt mal das UI upgraden, und zwar gefällt uns dieses Liquid Glass
> Design nicht. Das kann gerne nochmal ganz weg und ganz mit meinem Design hier oder
> mit dem Design-Style, den ich dir jetzt mitgebe, ausgetauscht werden.“

> „https://www.figma.com/@hijrat Sowas hierbei möchten wir
> auch diesen Farbwechsel haben, dass wenn man jetzt zum Beispiel Cloud nimmt, dass
> alles orange wird, wenn man. ChatGPT nimmt das alles so leicht grün wird auch wie bei
> ihm im Video und auch mit diesen ganzen Mikroanimationen.“

> „Ja, aber bei der Sprechblase, die quasi unten auftaucht, schau dir mal so Sachen an
> wie Super Whisper, Whisper Flow, Loom Voice, die Sachen, sowas. Und copy das einfach
> vom Aussehen. Diese Pille, die dort ist. Aber ansonsten, ja, bau das so.“

Damit ist die frühere Vorgabe abgelöst, die App solle „so ein bisschen liquidless“
sein (03.12.2026, als „Liquid Glass“ verstanden). Weiter gilt der Wortlaut vom
03.12.2026 zu anti-slop: „Das ist genauso etwas, was wir nämlich nicht haben möchten
beim Aussehen der Anwendung.“ Die App darf also nicht wie die generischen
KI-Oberflächen aussehen, die das Repository herausfiltert. Daraus folgen diese Regeln
*(Vorschlag)*:

- **Flächen:** Das Einstellungsfenster ist deckendes dunkles Grafit mit eigener
  Titelleiste, ohne Unschärfe des Systems (kein Mica, kein Acryl) und ohne
  Glas-Optik. Vorbild ist der Umschalter aus Hijrats Figma-Riff (siehe unten).
- **Routenfarbe:** Das ganze Fenster nimmt die Farbe der gewählten Route an,
  Claude Code orange, Codex grün; Verlauf, Schalter, Fokusring und Logo wechseln mit
  einer kurzen Überblendung. Die Route wählt ein Segment-Umschalter mit gleitender
  weißer Pille.
- **Diktier-Pille:** Das Overlay ist eine kleine, fast schwarze Kapsel mit hellem Rand
  und weißen Balken, die auf das Mikrofon reagieren, im Stil der Pille von Wispr Flow;
  der Live-Text steht hell daneben. Die Routenfarbe zeigt sich dort nur beim
  Abschließen.
- **Bewegung:** Kleine Animationen wie im Vorbild (gleitende Pille, federnde
  Schalter, nacheinander erscheinende Abschnitte). Ist unter Windows „Animationen
  reduzieren“ eingeschaltet, bewegt sich nichts.
- **Schrift:** Systemschrift Segoe UI Variable; keine mitgelieferten Webfonts.
- **Ausgeschlossen:** lila Verläufe, die Schrift Inter, Emojis als Symbole und
  generische Kartenraster.
- **Werte an einer Stelle:** Farben, Abstände, Radien und Zeiten liegen als
  CSS-Variablen an einer Stelle in `ui/` und werden nur von dort verwendet.
- **Dunkel:** Einstellungsfenster und Overlay sind dunkel; ein heller Modus ist nicht
  vorgesehen.

Die Einzelheiten (Farbwerte, Zeiten, Kontraste) stehen in `DESIGN.md`.

### Grundlage und Einordnung

Geprüft am 03.12.2026: das Repository
[miqdadbadjuber/anti-slop](https://github.com/miqdadbadjuber/anti-slop), Beschreibung
„Rules for an AI coding agent to filter out generic AI-generated UI designs, text, and
code.“, gelesen über die GitHub-Schnittstelle. Es enthält Regeln und Skills für
Oberflächen, Texte und Code. Die vier Ausschlüsse oben hat der bauende Agent
formuliert; dass sie wörtlich so im Repository stehen, ist nicht geprüft. Sie sind
Projektfestlegung, keine behauptete Vorschrift des Repositorys.

Geprüft am 05.12.2026: Hijrats Riff „Figma · Claude · ChatGPT“ auf
[figma.com/@hijrat](https://www.figma.com/@hijrat), Bild für
Bild ausgewertet, dazu die Pille von [Wispr Flow](https://wisprflow.ai) und das
Aufnahmefenster von [Superwhisper](https://superwhisper.com/docs/get-started/interface-rec-window).
Welche App mit „Loom Voice“ gemeint ist, ist nicht geklärt. Die Vorbilder geben die
Richtung vor; Farbwerte und Zeiten hat der bauende Agent daraus abgeleitet.

## Offline und Synchronisierung

Entfällt: Beide Routen brauchen das Internet, und es gibt nichts zu
synchronisieren. Ohne Verbindung zeigt das Overlay eine Meldung, und es wird nichts
getippt.

## Benachrichtigungen

Rückmeldungen erscheinen im Overlay und im Tooltip des Symbols im Infobereich;
Windows-Benachrichtigungen nutzt die App nicht. Jede Fehlermeldung nennt den nächsten
Schritt, etwa „Mikrofon nicht gefunden: in den Einstellungen ein anderes wählen“.
*(Vorschlag)*

## Barrierefreiheit

Das Einstellungsfenster ist vollständig mit der Tastatur bedienbar und zeigt einen
sichtbaren Fokus. Text erreicht mindestens ein Kontrastverhältnis von 4,5:1. Ist in
Windows „Animationseffekte“ ausgeschaltet, verzichten Overlay und Fenster auf
Bewegung (`prefers-reduced-motion`). *(Vorschlag)*

## Telemetrie und Absturzberichte

Die App sendet keine Telemetrie und keine Absturzberichte. Logs bleiben lokal und
enthalten weder Tokens noch Audio noch transkribierten Text. *(Vorschlag)*

## Store-Veröffentlichung

Entfällt: Transcribber ist ein internes Werkzeug und wird in keinem Store
veröffentlicht.

## KI-Dienste und generierte Inhalte

Dieser Abschnitt betrifft Dienste, mit denen Agenten bei der Entwicklung Inhalte
erzeugen oder prüfen. Die beiden Transkriptionsrouten sind Funktionen der App selbst
und im Abschnitt „Transkriptionsrouten“ geregelt. Freigegeben sind nach dem Standard
des Projektverantwortlichen (aus früheren Projekten) folgende
Dienste; eine eigene Freigabe im Wortlaut für dieses Projekt liegt noch nicht vor:

| Dienst | Wofür | Zugang |
| --- | --- | --- |
| Google Flow | Nano Banana für Bilder, Veo 3.1 und Omni 1.1 Flash für Videos | Abo; Bilder über den `gen`-Befehl (globaler Skill `gen-media`), sonst Browsersteuerung |
| Gemini-Schnittstelle | Nano Banana für Bilder, Veo 3.1 für Videos, Lyria für Musik, gemini-3.1-flash-tts-preview für Sprache, Auswertung von Bildern und Videos | `GEMINI_API_KEY` in der lokalen `.env` |
| ElevenLabs | Bevorzugt für generierte Soundeffekte; zusätzlich Musik | `ELEVENLABS_API_KEY` in der lokalen `.env`; globaler Skill `elevenlabs-audio` |
| Codex | Bilder erzeugen und bearbeiten | Codex-Anmeldung; über den `gen`-Befehl (globaler Skill `gen-media`) oder die Codex CLI |
| Antigravity | Videos ansehen und auf Fehler prüfen | Antigravity CLI |

Die Tabelle pflegt der Projektverantwortliche. Die Modellnamen stammen aus lokalen
Skills, nicht aus der Modellliste des Dienstes am 03.12.2026: Google Flow aus
`gen-media` (Dateistand 22.10.2026), das Sprachmodell aus `google-ai-studio-tts`
(Dateistand 27.04.2026). Andere kostenpflichtige Dienste zum Erzeugen oder Auswerten
von Inhalten nutzen Agenten nicht; ein weiterer kommt nur nach Entscheidung des
Projektverantwortlichen hinzu. Welche Agenten und Modelle die Arbeit selbst
erledigen, entscheidet das Workflow Harness. Agenten nutzen die freigegebenen
Dienste bis [OFFEN: Obergrenze der Kosten je Lauf] und halten die Kosten jedes Laufs
im Arbeitsbericht fest; ein Lauf ist eine Aufgabe mit einem Arbeitsbericht. Ist ein
Dienst im Abo und über die bezahlte Schnittstelle erreichbar, nehmen sie zuerst das
Abo: Bilder aus Google Flow und Codex über den `gen`-Befehl, der die Aufträge aller
Agenten nacheinander abarbeitet. Die Schnittstelle nutzen sie für viele Erzeugungen
am Stück, für Arten, die `gen` noch nicht kann, oder wenn das Abo gerade nicht
verfügbar ist.

Schlüssel kommen aus der lokalen `.env`. Ihr Inhalt wird nie angezeigt und gelangt
nie in versionierte Dateien, Prompts, Logs oder Berichte.

### Generierte Inhalte aktiv nutzen

- **Wo es hier hilft:** App-Symbol und Symbole im Infobereich, sowie gesprochene
  Testsätze (ElevenLabs oder Gemini-Sprache) als Testaudio für die
  Transkriptionsrouten.
- **Ideen sammeln:** Für Gestaltungsfragen wie das App-Symbol erzeugen Agenten etwa
  zehn Varianten und greifen die besten auf. Ideenmaterial bleibt unter
  `.harness/runs/`; ins Projekt kommt nur, was verwendet wird.
- **Dienste vergleichen:** Für das App-Symbol wird derselbe Auftrag mit Codex und mit
  Nano Banana erzeugt; die Wahl wird mit Grund festgehalten.
- **Erst ein kleiner Stiltest:** Zwei oder drei Entwürfe werden im echten
  Infobereich und Fenster geprüft, bevor weitere entstehen.
- **Bauen und Prüfen getrennt:** Ein anderes Modell als das erzeugende vergleicht das
  Ergebnis mit dem Auftrag und den Regeln im Abschnitt „Gestaltung“ und entscheidet
  über bestanden oder nicht bestanden. Erst danach schaut ein Mensch darauf.
- **Aktuelle Prompt-Hinweise:** Vor einer Generierungsaufgabe prüft der Agent die
  aktuellen offiziellen Prompt-Hinweise des Dienstes, soweit ein Skill sie nicht
  bereits mit Prüfdatum bereithält.
- **Herkunft festhalten:** Für jeden verwendeten generierten oder fremden Inhalt
  stehen Werkzeug, Modell, Prompt, Vorlage, Datum, gewählte Variante und Lizenz in
  `docs/provenance.md`; die Datei entsteht mit dem ersten solchen Inhalt.

### Browsersteuerung

- Der Agent arbeitet im angemeldeten Chrome des Projektverantwortlichen in einem
  eigenen Tab. Es steuert immer nur ein Agent gleichzeitig den Browser.
- Anmelden muss sich immer ein Mensch; der Agent tippt nie ein Passwort ein.
- Er ändert nichts am Konto, kauft kein Guthaben und schließt kein Upgrade ab.
- Sicherheitsabfragen wie „Ich bin kein Roboter“ löst, umgeht oder automatisiert er
  nie; er meldet sie dem Projektverantwortlichen in einem Satz und arbeitet an
  anderem weiter.
- Klappt ein Weg nach zwei oder drei Versuchen nicht, nimmt er einen anderen, etwa
  die Schnittstelle, und vermerkt den Punkt für später.

### Kennzeichnung

Transcribber ist seit dem 13.12.2026 öffentlich, als inoffizielles Forschungsprojekt
unter Apache-2.0 und ohne Store. Generierte Inhalte wie das App-Symbol stehen mit
ihrer Herkunft in `docs/provenance.md`. Ob die geltende Rechtslage für veröffentlichte
generierte Inhalte mehr verlangt, ist noch zu prüfen.

## Arbeitsweise der Agenten

### Workflow Harness

Größere Arbeiten laufen über das installierte Workflow Harness
(`%USERPROFILE%\harness-workflow` auf dem Rechner des Projektverantwortlichen) im Modus `efficient`. Eine
`.harness/config.md` gibt es am 03.12.2026 noch nicht; bis `/harness-init` sie
anlegt, gilt `efficient` als Standard. `efficient` zielt auf dasselbe Ergebnis wie
`quality` mit dem geringsten Gesamtverbrauch; eine einzelne Aufgabe kann den Modus
ausdrücklich ändern. Das Harness entscheidet, wie Arbeit zugeschnitten, verteilt,
geprüft und festgehalten wird, auch welches Modell welchen Schritt übernimmt.

- **Ziel zuerst:** Größere Aufgaben beginnen mit Abnahmekriterien, die sich mit Ja
  oder Nein beantworten lassen. Ein freigegebenes Ziel in `.harness/spec.md` bleibt
  während der Arbeit unverändert.
- **Bauen und Prüfen getrennt:** Ein anderer Agent oder ein anderes Modell als das
  bauende prüft das Ergebnis gegen die Abnahmekriterien.
- **Ablagen:** Projektwissen und Umgebungsfallen stehen in `.harness/notes/`,
  Lauf- und Prüfartefakte in `.harness/runs/`; diese werden nicht eingecheckt.
- **Arbeitsbericht:** Jeder abgeschlossene Arbeitsschritt endet mit einem kurzen
  Bericht: Ergebnis, durchgeführte Prüfungen mit Ergebnis, Kosten bezahlter Dienste,
  Abweichungen von dieser Datei und offene Punkte.

### Sparsam arbeiten

Ziel ist das bestmögliche Ergebnis bei möglichst geringem Gesamtverbrauch an Zeit,
Tokens und Geld. Qualität, Tests und unabhängige Prüfung werden dafür nie gesenkt.

- **Gezielt lesen:** Lies von dieser Datei und vom Code die Abschnitte, die die
  Aufgabe betreffen. Große Dateien werden über Überschriften und Suche erschlossen,
  nicht vollständig geladen.
- **Breite Suche abgeben:** Wer viele Dateien oder Quellen durchsuchen muss, gibt das
  an einen Hilfsagenten ab, der nur das Ergebnis mit Fundstellen zurückgibt.
- **Ergebnisse statt Verläufe übergeben:** Zwischen Arbeitsschritten wandert ein
  Ergebnis als Datei mit Belegen, nicht der Gesprächsverlauf.
- **Nichts doppelt holen:** Was bereits abgerufen, recherchiert oder erzeugt ist, wird
  wiederverwendet, solange es gültig ist; das gilt auch für die Recherche unter
  `docs/research/`.
- **Ansatz wechseln statt wiederholen:** Scheitert derselbe Weg dreimal, wird die
  Ursache auf einer höheren Ebene gesucht, etwa im Verständnis der Aufgabe, im
  Zuschnitt, im Plan oder im Werkzeug, statt weitere Versuche zu starten.
- **Kurz berichten:** Berichte nennen zuerst das Ergebnis, dann Belege und offene
  Punkte, ohne den Arbeitsweg nachzuerzählen.

### Sprache

Das Gespräch mit dem Projektverantwortlichen ist deutsch. Code, Bezeichner, Kommentare
und Agenten-Artefakte sind englisch. Alles, was Nutzer in der App sehen, ist deutsch
*(Vorschlag)*. Deutsche Texte verwenden korrekte Umlaute und ß.

### Zugangsdaten

Schlüssel für die KI-Dienste liegen nur lokal in der `.env`. Die Tokens der
CLI-Anmeldungen in `~/.claude/.credentials.json` und `~/.codex/auth.json` gehören
Claude Code und Codex. Agenten zeigen Schlüssel und Tokens nie an, kopieren sie nicht
in Prompts, Logs, Berichte, Testdaten oder versionierte Dateien, übergeben sie nicht
auf der Kommandozeile und verändern die Anmeldedateien nie. Wird die `.env` in einem
weiteren Arbeitsordner benötigt, wird sie kopiert, ohne ihren Inhalt anzuzeigen.

### Mehrere Agenten gleichzeitig

Laufen mehrere Agenten zur selben Zeit, dürfen sie sich nicht gegenseitig stören.

- **Eigener Arbeitsordner pro parallelem Lauf:** ein eigener Git-Worktree, sobald das
  Repository besteht; bis dahin arbeitet nur ein Agent schreibend am Code.
- **Sperren für Gemeinsames:** Der globale Hotkey, das Mikrofon und das Tippen in das
  Fenster mit dem Fokus gibt es nur einmal. Wer die App startet, legt
  `.harness/runs/app.lock` mit Laufname und Uhrzeit an; andere warten. Dasselbe
  gilt für `src-tauri/target/` bei einem Build im selben Ordner. *(Vorschlag)*
- **Getrennte Prozesse:** Jeder Lauf nutzt eigene Logs. Eine laufende Instanz des
  Projektverantwortlichen bleibt unberührt.
- **Nie fremde Arbeit anfassen:** Kein Lauf beendet fremde Prozesse, setzt fremde
  Dateien zurück oder committet sie.
- **Leistung teilen:** Unabhängige Tests laufen parallel, solange ein Viertel von
  Arbeitsspeicher und Prozessor frei bleibt. Leistungsmessungen laufen allein.

### Projekt sauber halten

Agenten dürfen während der Arbeit beliebig Hilfsdateien anlegen. Bevor eine Aufgabe
als abgeschlossen gilt, räumen sie alles auf, was danach nicht mehr gebraucht wird.

- Prüf- und Laufartefakte, Testaufnahmen und Probe-Antworten liegen von Anfang an
  unter `.harness/runs/`, nicht im Projektstamm oder zwischen dem Produktcode.
- Skripte, die Inhalte erzeugen oder verändern, sind deren reproduzierbare Quelle
  und bleiben versioniert in `scripts/`. Einmalige Wegwerfskripte, Zwischenstände,
  Duplikate und Entwürfe werden entfernt.
- Aufgeräumt wird nur, was die eigene Aufgabe erzeugt hat. Dateien des
  Projektverantwortlichen, anderer Sitzungen oder bestehende Inhalte werden nicht
  gelöscht; vermutlich Überflüssiges wird aufgelistet, und der
  Projektverantwortliche entscheidet. Im Zweifel bleibt eine Datei erhalten und steht
  mit Grund im Arbeitsbericht.

## Kleine Verantwortlichkeiten und begründete Abstraktionen

Für Transcribber gilt die praktische Anwendung von SRP (Single Responsibility
Principle), DRY (Don't Repeat Yourself) und KISS (Keep It Simple).

- **Eine klare Zuständigkeit:** Jedes Modul hat einen beschreibbaren
  Verantwortungsbereich, wie im Abschnitt „Architektur und Datenfluss“ festgelegt.
  Fasse zusammen, was fachlich zusammengehört und aus denselben Gründen geändert
  wird; trenne, was unabhängige Änderungsgründe hat. Klein heißt fachlich
  überschaubar, nicht möglichst wenige Zeilen.
- **Eine Regel, eine Stelle:** Dieselbe fachliche Regel, Berechnung oder
  Konfiguration wird an genau einer maßgeblichen Stelle gepflegt. Ähnlich
  aussehender Code mit unterschiedlicher Bedeutung muss nicht zusammengeführt
  werden. Prüfungen an System- und Vertrauensgrenzen, etwa Serverantworten und die
  Einstellungsdatei, bleiben erhalten.
- **Verständlich und gezielt erweiterbar:** Ziel ist ein beherrschbares System mit
  klaren Zuständigkeiten, stabilen Verträgen und sinnvollen Erweiterungspunkten. Die
  kurzfristig kleinste Lösung ist nicht automatisch die beste, ein vorsorgliches
  Universalsystem ohne Anwendungsfall ebenso wenig.
- **Abstraktionen brauchen einen Grund:** Traits, zusätzliche Module oder Schichten
  entstehen nur für ein konkretes Problem, etwa getrennte Zuständigkeiten, echte
  Wiederverwendung, einen Erweiterungsvertrag, die Kapselung eines externen Dienstes
  oder eine Testgrenze. Halte im Arbeitsbericht kurz fest, welches Problem sie löst
  und warum eine einfachere Lösung nicht reicht.
- **Vorhandenes vor Eigenbau:** Nutze geeignete Funktionen von Tauri, der
  Windows-Schnittstelle und vorhandenen Crates, bevor eine eigene Lösung für dieselbe
  Aufgabe entsteht. Neue Abhängigkeiten nur mit Grund im Arbeitsbericht.
- **Klare Namen:** Technische Namen sind englisch, eindeutig und beschreiben Inhalt
  oder Aufgabe. Derselbe Begriff heißt projektweit gleich.
- **Werte nicht verstreuen:** Grenzwerte wie Pausenlänge und Zeitlimits liegen
  zentral als Konstanten oder in den Einstellungen, Farben und Abstände als
  CSS-Variablen.
- **Fehler sichtbar machen:** Fehlerpfade protokollieren die Ursache und zeigen eine
  verständliche Meldung mit dem nächsten Schritt; Fehler werden nicht still
  verschluckt. Kein `unwrap()` auf Werten von außen. *(Vorschlag)*
- **Kein Pauschalumbau:** Vereinfachungen erfolgen im beauftragten Umfang. Diese
  Grundsätze erlauben keinen ungefragten Umbau bestehenden Codes.

Ein Entwurfsbeispiel für Transcribber: Beide Routen erfüllen denselben kleinen
Vertrag (Audio hinein, Ereignisse „vorläufig“, „final“ und „Fehler“ heraus). Der
Satzpuffer, das Overlay und das Tippen kennen nur diesen Vertrag, nicht die Route.
Die Abstraktion ist begründet, weil es zwei echte Umsetzungen gibt und der
Satzpuffer ohne Netz testbar wird. *(Vorschlag)*

### Grundlage und Einordnung

Geprüft am 03.12.2026: Robert C. Martins Erläuterung des
[Single Responsibility Principle](https://blog.cleancoder.com/uncle-bob/2014/05/08/SingleReponsibilityPrinciple.html)
und Thomas und Hunts [DRY-Kapitel aus The Pragmatic Programmer](https://media.pragprog.com/titles/tpp20/dry.pdf).
Diese praktische Auslegung ist unser Projektstandard, keine behauptete Vorschrift
dieser Quellen.

## Tests: erst rot, dann grün

Automatisierte Tests gehören verbindlich zur Entwicklung. Definiere bei neuen oder
geänderten Funktionen das überprüfbare Verhalten und sichere Regeln, Integrationen und
kritische Abläufe mit Tests auf passender Ebene ab. Teste beobachtbares Verhalten und
Fehlerfälle; bilde nicht die Implementierung im Test nach.

- **Erst rot, dann grün:** Ein neuer oder wesentlich geänderter Test zählt erst als
  Nachweis, wenn er nachweislich aus dem vorgesehenen fachlichen Grund fehlgeschlagen
  ist und danach mit korrektem Verhalten besteht. Bei einer Fehlerbehebung
  reproduziert er zuerst den Fehler. Ein Compilerfehler, ein fehlendes Testsetup oder
  ein pauschales Fehlschlagen ersetzt diesen Nachweis nicht.
- **Nichts passend machen:** Ändere keine Anforderungen, Grenzwerte, Erwartungen oder
  Referenzdaten, nur um einen Lauf grün zu machen.
- **Passende Ebene:** Unit-Tests mit `cargo test` für Umrechnung auf 16 kHz,
  WAV-Kodierung, Pausenerkennung mit synthetischen Signalen, Satzpuffer,
  Auswertung der Servernachrichten und Laden der Einstellungen mit Standardwerten.
  Integrationstests der Routen gegen einen lokalen Test-Server, der gespeicherte
  Nachrichten aus `src-tauri/tests/fixtures/` abspielt. Der echte Ablauf wird auf
  dem Windows-11-Rechner des
  Projektverantwortlichen geprüft: Tippen in Windows Terminal und einen Texteditor.
  Mocks ersetzen nie die Integration, die gerade geprüft wird. *(Vorschlag)*
- **Keine echten Schnittstellen in Tests:** Tests nutzen gespeicherte, anonymisierte
  Beispielantworten ohne Tokens. Die echten Routen werden nur in ausdrücklichen
  Läufen aufgerufen, mit synthetischer Sprache, und im Arbeitsbericht genannt.
- **Wiederholbar:** Tests laufen unabhängig von der Reihenfolge, warten auf
  überprüfbare Zustände statt auf feste Pausen und räumen auf, was sie anlegen.
  Tests tippen nie in echte Fenster. *(Vorschlag)*
- **Ehrlich auswerten:** Fehlende, übersprungene oder abgebrochene Pflichtprüfungen sind
  kein Erfolg. Halte Testkennung, beobachteten Fehler und den grünen Lauf fest.
- **Gezielt testen:** Während der Arbeit laufen nur die Tests, die die Änderung betrifft:
  der gerade rote Test, die Tests der geänderten Module und die ihrer direkten Nutzer,
  ausgewählt mit `cargo test --manifest-path src-tauri/Cargo.toml <filter>`. Die
  vollständige Testsuite läuft nicht nach jeder kleinen Änderung, sondern einmal am
  Ende einer größeren Aufgabe, vor dem Commit, zusammen mit `cargo clippy
  --manifest-path src-tauri/Cargo.toml -- -D warnings` und `cargo fmt
  --manifest-path src-tauri/Cargo.toml --check` *(Vorschlag)*. Berührt eine Änderung
  Gemeinsames wie `Cargo.toml`, `tauri.conf.json` oder gemeinsame Testhilfen,
  wird die Auswahl breiter. Schlägt die volle Suite fehl, laufen beim Beheben nur die
  fehlgeschlagenen Tests erneut, nach der letzten Korrektur die volle Suite noch
  einmal.

Die Rot-Grün-Pflicht übernimmt die Testintegrität des Workflow Harness
(`SPEC/02-yardstick.md`, F1).

## UI-Workflow

1. Arbeite in kleinen, klar abgegrenzten Aufgaben. Baue zuerst wiederverwendbare
   Bausteine wie Schalter, Auswahllisten, Hotkey-Feld und Titelleiste.
2. Halte Daten, Zustände und Verhalten von der Darstellung getrennt: Die Logik liegt
   in Rust, `ui/` zeigt nur an und ruft Befehle auf.
3. Nutze die Werte aus dem Abschnitt „Gestaltung“; neue Werte werden erst
   festgehalten, dann verwendet.
4. Öffne das Ergebnis im echten Fenster unter Windows 11, erstelle Screenshots bei
   100 % und 150 % Anzeigeskalierung *(Vorschlag)* und prüfe Abstände, Lesbarkeit,
   Kontrast und Bewegung. Teste die Bedienung mit Maus und Tastatur.
5. Lies die tatsächliche Struktur zurück, etwa das DOM über die
   WebView2-Entwicklertools, statt dich auf die eigene Änderung zu verlassen.
6. Korrigiere erkannte Fehler und prüfe erneut. Erst danach folgt der nächste
   Baustein.

## Fertig heißt fertig

Eine Aufgabe gilt erst als fertig, wenn alle zutreffenden Punkte erfüllt sind; nicht
zutreffende Punkte werden mit Grund markiert.

1. Verhalten und Abnahmekriterien standen vor der Umsetzung fest, ebenso das Prinzip,
   dem die Änderung dient.
2. Tests auf passender Ebene sind nachweislich erst rot und dann grün.
3. Das Ergebnis wurde in der echten App auf Windows 11 gesehen, nicht nur im Test.
4. Fehlerpfade protokollieren die Ursache und zeigen eine verständliche Meldung mit
   dem nächsten Schritt.
5. Keine Zugangsdaten in Code, Logs, Berichten, Testdaten oder versionierten Dateien.
6. Die Herkunft generierter und fremder Inhalte ist festgehalten.
7. Ein unabhängiger Agent oder ein anderes Modell hat die Änderung gegen diese Liste
   geprüft; berührte feste Projektentscheidungen sind abgestimmt.
8. Alles, was die Arbeit vorübergehend angelegt hat, ist aufgeräumt.
9. Das Diktat wurde in Windows Terminal und in einem Texteditor geprüft: Text kommt
   vollständig an, die Zwischenablage ist unverändert, solange „In die Zwischenablage
   kopieren“ aus ist, und enthält sonst danach genau den ganzen Text, Enter nur bei
   eingeschalteter Einstellung. *(Vorschlag)*
10. Abgelaufene oder fehlende Anmeldung, fehlendes Netz und fehlendes Mikrofon zeigen
    je eine Meldung mit dem nächsten Schritt. *(Vorschlag)*
11. Bei Änderungen am heißen Pfad ist die Verzögerung vom Satzende bis zum Tippen
    gemessen und im Arbeitsbericht genannt. *(Vorschlag)*
12. Release-Build, `cargo clippy` und `cargo fmt --check` sind ohne Befund.
    *(Vorschlag)*

Entfällt aus dem App-Profil: Prüfung im Offline-Betrieb, weil die App ohne Internet
nicht arbeitet; heller Modus, weil die App nur dunkel ist; kleinster Bildschirm, weil
die Fenster feste Mindestgrößen haben.

## Rechtliches

Diese Vorgaben ersetzen keine Rechtsberatung. Vor einer Weitergabe prüft der
Projektverantwortliche die betroffenen Punkte.

- **Nutzungsbedingungen:** Beide Routen sind private Schnittstellen der Abos des
  Projektverantwortlichen und werden außerhalb der Programme von Anthropic und OpenAI
  genutzt. Ob die Nutzungsbedingungen das erlauben, ist ungeprüft; [OFFEN:
  Nutzungsbedingungen von Anthropic und OpenAI für diese Nutzung prüfen und
  entscheiden].
- **Daten:** Die Stimme des Projektverantwortlichen und alles, was im Raum gesagt
  wird, geht an Anthropic oder OpenAI. Bei der Codex-Route speichert der Server das
  Audio laut Antwort 30 Tage. Mit „Aufnahmen behalten“ (standardmäßig die
  letzten 5 Diktate) bleiben Audio und erkannter Text der neuesten Diktate lokal auf dem
  PC liegen (Wunsch des Projektverantwortlichen und eines Mitentwicklers, 13.12.2026); nichts davon
  wird gesendet *(Vorschlag)*. Ob weitere Pflichten entstehen, etwa wenn andere Personen
  im Raum mitgesprochen werden, ist ungeprüft.
- **Lizenzen:** Die Lizenzen der Crates werden vor einer Weitergabe geprüft. Schriften
  werden nicht mitgeliefert (Systemschrift Segoe UI Variable). Generierte Symbole
  stehen mit Herkunft in `docs/provenance.md`.
- **Telemetrie:** Die App sendet keine Telemetrie *(Vorschlag)*, wie im Abschnitt
  „Telemetrie und Absturzberichte“ beschrieben.
- **Store:** Entfällt. Transcribber ist seit dem 13.12.2026 als inoffizielles
  Forschungsprojekt unter Apache-2.0 öffentlich, ohne Store.

## Offene Punkte

- Workflow Harness im Projekt einrichten (`/harness-init`).
- [OFFEN: Nutzungsbedingungen von Anthropic und OpenAI für diese Nutzung prüfen und
  entscheiden]
- [OFFEN: Git-Repository anlegen, Name und Sichtbarkeit]
- [OFFEN: Soll die App das Zielfenster beim Start merken und das Tippen anhalten, wenn
  der Fokus wechselt?]
- [OFFEN: Standard-Diktiersprache, vorgeschlagen Deutsch]
- [OFFEN: Wie erkennt die App ein abgelaufenes Codex-Token, etwa an der Antwort 401?]
- Beide Routen mit deutscher Sprache prüfen; die Proben vom 03.12.2026 nutzten nur
  Englisch.
- Ratenbegrenzung und Höchstdauer je Anfrage (Codex) und je Stream (Claude Code)
  ermitteln.
- Anonymisierte Beispielantworten beider Routen ohne Tokens unter
  `src-tauri/tests/fixtures/` ablegen; Rohantworten der Proben sind bisher nicht
  gespeichert.
- [OFFEN: Obergrenze der Kosten je Lauf]
- Soll Transcribber mit Windows starten, damit die App „dauerhaft aktiv“ ist? Ein
  Autostart ist bisher nicht vorgesehen.
- Die Leitregel, die Prinzipien und alle als *(Vorschlag)* markierten technischen
  Entscheidungen bestätigen oder streichen.
- Modellnamen der KI-Dienste mit der Modellliste der Dienste abgleichen; sie stammen
  aus lokalen Skills.
- Nach dem ersten Release-Build Größe der Programmdatei, Speicherbedarf im Leerlauf
  und Verzögerung bis zum Tippen messen und hier festhalten.
