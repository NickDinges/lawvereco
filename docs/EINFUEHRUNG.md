# lawvereco – Einführung für Einsteiger

*Copyright (c) 2026 Nick Dinges · Lizenz: Mozilla Public License 2.0 (siehe `LICENSE`)*
*English version: [INTRODUCTION.md](INTRODUCTION.md)*

Diese Anleitung erklärt die Bibliothek **lawvereco** so, dass man sie mit Schulwissen auf Abiturniveau versteht und benutzen kann. Programmierkenntnisse in *einer* der fünf Sprachen (Python, PHP, Go, C#, Rust) reichen aus. Alle Beispiele stehen in Python, denn Python liest sich am leichtesten. Der Code selbst (Bezeichner, Kommentare, Ausgaben) ist durchgehend englisch, wie in der Bibliothek. In den anderen Sprachen sieht der Code fast genauso aus (siehe Kapitel 8).

## Warum heißt die Bibliothek „lawvereco“?

Gesprochen wird es **„Lawvere & Co.“**. F. William Lawvere war der Mathematiker, der 1973 bemerkte: Entfernungen (zum Beispiel Fahrzeiten) verhalten sich wie die Pfeile einer Kategorie. Man kann sie hintereinander ausführen, und dabei werden sie addiert. Genau auf dieser Idee baut die Bibliothek auf: Lawvere ist die Inspiration, die Bibliothek ist „seine Idee und Co.“. Außerdem steckt im Namen **Co-Design**, also das Ingenieursverfahren, dem der Solver folgt, und **„co-“**, das in der Kategorientheorie die „gespiegelte“ Variante eines Begriffs bezeichnet. Den mathematischen Hintergrund (auf Englisch) erklärt [THEORY.md](THEORY.md).

---

## Inhalt

1. [Worum geht es?](#1-worum-geht-es)
2. [Die Grundidee in einem Bild: Lego für Lieferketten](#2-die-grundidee-in-einem-bild-lego-für-lieferketten)
3. [Mathematik, die du schon kennst: Verkettung von Funktionen](#3-mathematik-die-du-schon-kennst-verkettung-von-funktionen)
4. [Kategorien – Objekte, Pfeile, Verkettung](#4-kategorien--objekte-pfeile-verkettung)
5. [Funktoren und natürliche Transformationen](#5-funktoren-und-natürliche-transformationen)
6. [Vom Prinzip zur Fertigung: Rechenregeln und Pareto-Front](#6-vom-prinzip-zur-fertigung-rechenregeln-und-pareto-front)
7. [Mehrere Aufträge, begrenzte Maschinen: Kapazitätsplanung](#7-mehrere-aufträge-begrenzte-maschinen-kapazitätsplanung)
8. [Installation und erste Schritte in allen fünf Sprachen](#8-installation-und-erste-schritte-in-allen-fünf-sprachen)
9. [Das große Beispiel: ein Fahrradrahmen](#9-das-große-beispiel-ein-fahrradrahmen)
10. [Übersicht aller Funktionen](#10-übersicht-aller-funktionen)
11. [Grenzen und typische Fehler](#11-grenzen-und-typische-fehler)
12. [Glossar](#12-glossar)

---

## 1. Worum geht es?

Ein Fertigungsauftrag lässt sich fast immer auf viele Arten erfüllen. Ein Bauteil kann bei verschiedenen Partnern entstehen, in verschiedenen Verfahren (Fräsen, 3D-Druck, Laminieren) und aus verschiedenen Materialien. Dazwischen liegen Transporte. Jede Variante dauert unterschiedlich lange, kostet unterschiedlich viel und ist unterschiedlich zuverlässig.

lawvereco beantwortet drei Fragen:

| Frage | Baustein in lawvereco |
|---|---|
| Welche Arbeitsschritte passen überhaupt zusammen? | **Kategorien** (Kapitel 4–5) |
| Welche Wege sind *gute Kompromisse* aus Zeit, Kosten und Risiko? | **Pareto-Suche** (Kapitel 6) |
| Wie verteile ich *mehrere* Aufträge auf Maschinen, die nicht unbegrenzt Zeit haben? | **Kapazitätsplanung** (Kapitel 7) |

---

## 2. Die Grundidee in einem Bild: Lego für Lieferketten

Stell dir jeden Arbeitsschritt als **Kästchen mit einem Eingang und einem Ausgang** vor:

```
  [Alu-Block] ──Fräsen──▶ [gefrästes Teil] ──Eloxieren──▶ [veredeltes Teil]
```

Zwei Kästchen darf man nur zusammenstecken, wenn der **Ausgang des ersten zum Eingang des zweiten passt**. Das Ergebnis ist wieder ein Kästchen, nur ein größeres. So entsteht aus vielen kleinen Schritten die ganze Lieferkette. Eine unsinnige Reihenfolge (etwa „erst prüfen, dann fräsen“) lässt sich gar nicht erst zusammenbauen.

Auf jedem Kästchen steht außerdem eine **Zahl** (z. B. Dauer in Tagen). Beim Zusammenstecken werden die Zahlen nach einer **Rechenregel** verrechnet:

| Kennzahl | Schritte hintereinander | Schritte gleichzeitig (parallel) |
|---|---|---|
| Zeit | addieren: 2 Tage + 1 Tag = 3 Tage | Maximum: der langsamere Zweig bestimmt |
| Kosten | addieren | addieren |
| Zuverlässigkeit | multiplizieren: 90 % · 80 % = 72 % | multiplizieren |
| Kapazität | Minimum (der Engpass zählt) | Minimum |

Der Bauplan bleibt immer gleich, nur die Rechenregel wechselt. Genau diese Trennung macht die Mathematik der **Kategorientheorie** möglich.

---

## 3. Mathematik, die du schon kennst: Verkettung von Funktionen

Aus dem Mathematikunterricht kennst du die **Verkettung** zweier Funktionen:

$$ (g \circ f)(x) = g(f(x)) $$

Man liest das als „g nach f“: **erst f, dann g**. Zum Beispiel mit f(x) = x + 2 und g(x) = 3x:

$$ (g \circ f)(1) = g(f(1)) = g(3) = 9 $$

Drei Eigenschaften der Verkettung sind entscheidend:

1. **Passende Bereiche:** g ∘ f ergibt nur Sinn, wenn f Werte liefert, die g verarbeiten kann.
2. **Assoziativität:** Bei drei Funktionen ist die Klammerung egal: h ∘ (g ∘ f) = (h ∘ g) ∘ f. Man kann also einfach „h ∘ g ∘ f“ schreiben.
3. **Identität:** Die Funktion id(x) = x ändert nichts: f ∘ id = f und id ∘ f = f.

Die Kategorientheorie nimmt **genau diese drei Eigenschaften** und vergisst den Rest: Es muss nicht mehr um Zahlen oder Funktionen gehen. Es geht um *irgendwelche Dinge* und *irgendwelche Übergänge* zwischen ihnen, solange die drei Regeln gelten.

> **Wichtig für die Bibliothek:** `compose(g, f)` bedeutet immer g ∘ f, also **erst f, dann g**, genau wie in der Schule.

---

## 4. Kategorien – Objekte, Pfeile, Verkettung

### 4.1 Definition in einfachen Worten

Eine **Kategorie** besteht aus

- **Objekten** (Punkte, z. B. Fertigungszustände wie „roh“, „gefräst“, „geprüft“),
- **Pfeilen** (auch *Morphismen*) von einem Objekt zu einem anderen (z. B. der Arbeitsschritt „Fräsen“ von „roh“ nach „gefräst“),
- einer **Verkettung** von Pfeilen, wenn das Ende des einen der Anfang des anderen ist,
- einem **Identitätspfeil** an jedem Objekt („nichts tun“),

und es gelten **Assoziativität** und die **Identitätsregel** aus Kapitel 3.

In lawvereco sind Objekte und Pfeile einfach **Nummern** (0, 1, 2, …). Das klingt nüchtern, ist aber der Grund für die hohe Geschwindigkeit: Der Computer muss keine komplizierten Objekte verwalten, sondern nur Zahlen in einer Tabelle.

### 4.2 Erstes Beispiel: die Uhr mit 4 Stunden

Stell dir eine Uhr mit nur 4 Stunden vor (0, 1, 2, 3; nach 3 kommt wieder 0). Sie hat ein einziges Objekt („die Uhr“) und vier Pfeile: „0, 1, 2 oder 3 Stunden weiterdrehen“. Erst 3 Stunden, dann 1 Stunde weiterdrehen ergibt 4 Stunden, also wieder 0. Das ist Rechnen *modulo 4*.

```python
from lawvereco import Builder

b = Builder()
o = b.object()                                         # a single object
g = [b.id(o)] + [b.morphism(o, o) for _ in range(3)]   # g[k] = "turn forward k hours"
for i in range(4):
    for j in range(4):
        b.compose(g[i], g[j], g[(i + j) % 4])          # i hours after j hours
clock = b.build()
clock.verify()                                         # checks the laws
print(clock.compose(g[1], g[3]))                       # → 0
```

Was passiert hier?

- `b.object()` legt ein Objekt an. Sein Identitätspfeil entsteht **automatisch**, `b.id(o)` liefert ihn.
- `b.morphism(a, b)` legt einen Pfeil von a nach b an und gibt seine Nummer zurück.
- `b.compose(g, f, h)` trägt ein: „g nach f ergibt h“.
- `b.build()` erzeugt die fertige, unveränderliche Kategorie.
- `verify()` prüft, ob alle nötigen Verkettungen eingetragen sind und ob die Assoziativität gilt. Fehlt etwas, gibt es eine Fehlermeldung, und genau das ist gewollt: Fehler im Modell fallen sofort auf.

### 4.3 Zweites Beispiel: Fertigungszustände (die „Kette“)

Für die Fertigung brauchen wir eine besonders einfache Kategorie: Zustände in einer festen Reihenfolge, und man darf nur **vorwärts**.

```
  roh (0) ──▶ bearbeitet (1) ──▶ veredelt (2) ──▶ geprüft (3)
```

Von jedem Zustand zu jedem *späteren* Zustand gibt es genau einen Pfeil, rückwärts keinen. lawvereco baut diese Kategorie mit einem Befehl:

```python
from lawvereco import Category
states = Category.chain(4)       # raw → machined → surface-finished → inspected
```

Später prüft die Bibliothek jeden Arbeitsschritt gegen diese Kategorie. Ein Schritt „geprüft → veredelt“ (also Eloxieren *nach* der Prüfung) wird abgelehnt, weil es keinen solchen Pfeil gibt.

### 4.4 Wie die Kategorie im Speicher liegt

Für Neugierige: Eine fertige Kategorie liegt in **einem einzigen zusammenhängenden Speicherblock**, wie eine lange Zahlenreihe:

```
[ Quelle jedes Pfeils | Ziel jedes Pfeils | Identitäten | sortierte Pfeile | Verkettungstabelle ]
```

Das hat zwei Vorteile:

- **Schnell:** Ein Nachschlagen dauert wenige Nanosekunden.
- **Kaum Speicherfragmentierung:** Der Speicher wird nicht in viele kleine Stücke zerteilt.

Die Verkettungstabelle ist eine *Hashtabelle*: Aus den Nummern von g und f berechnet eine Formel direkt die Stelle, an der das Ergebnis steht.

---

## 5. Funktoren und natürliche Transformationen

### 5.1 Funktor = strukturtreue Übersetzung

Ein **Funktor** übersetzt eine Kategorie in eine andere: Jedes Objekt bekommt ein Bild-Objekt, jeder Pfeil einen Bild-Pfeil. Dabei muss die Verkettung **erhalten bleiben**:

$$ F(g \circ f) = F(g) \circ F(f) \qquad \text{und} \qquad F(\mathrm{id}) = \mathrm{id} $$

**Beispiel „gerade/ungerade“** (im Code `parity`): Wir übersetzen die 4-Stunden-Uhr in eine 2-Stunden-Uhr, indem wir nur merken, ob die Stundenzahl gerade (0) oder ungerade (1) ist. Das ist ein Funktor, denn „gerade + ungerade = ungerade“ gilt vor und nach der Übersetzung.

```python
from lawvereco import Functor
F = Functor(clock, parity, [0], [0, 1, 0, 1])   # arrow 0→0, 1→1, 2→0, 3→1
```

Der Funktor wird **beim Anlegen geprüft**. Wäre die Übersetzung nicht strukturtreu (zum Beispiel `[0, 1, 1, 1]`), meldet die Bibliothek einen Fehler.

**Wozu in der Praxis?** Die Daten der Partner liegen in unterschiedlichen Formaten vor. Eine Übersetzung zwischen zwei Datenformaten lässt sich als Funktor beschreiben. Dann ist garantiert, dass beim Übersetzen keine Zusammenhänge verloren gehen.

### 5.2 Natürliche Transformation = Übergang zwischen zwei Übersetzungen

Hat man zwei Funktoren F und G zwischen denselben Kategorien, kann man fragen, ob man „glatt“ von F nach G wechseln kann. Eine **natürliche Transformation** wählt dafür für jedes Objekt einen Pfeil von F(Objekt) nach G(Objekt). Dabei muss jedes „Quadrat“ aufgehen:

```
  F(a) ──F(f)──▶ F(b)
   │              │
  α_a            α_b        Bedingung:  G(f) ∘ α_a  =  α_b ∘ F(f)
   ▼              ▼
  G(a) ──G(f)──▶ G(b)
```

In lawvereco: `NatTrans(F, G, components)`. Auch hier wird die Bedingung beim Anlegen geprüft. Für den Einstieg in die Fertigungsplanung brauchst du dieses Werkzeug nicht. Es ist für fortgeschrittene Datenmodelle gedacht.

---

## 6. Vom Prinzip zur Fertigung: Rechenregeln und Pareto-Front

### 6.1 Das Netz

Wir kombinieren jetzt **Zustand** und **Ort**: Ein Knoten im Netz ist ein Paar wie „roh, im Lager“ oder „fertig, bei Fräserei Nord“. Es gibt zwei Arten von Kanten:

- **Prozessschritt** (`step`): ändert den Zustand an einem Ort, z. B. „Fräsen bei Fräserei Nord: roh → fertig“. Wird gegen die Zustandskategorie geprüft.
- **Transport** (`transport`): ändert den Ort, der Zustand bleibt gleich.

Jede Kante trägt eine **Kennzahl** (im Code `Kpi`): Tage, Euro, Zuverlässigkeit, Kapazität.

### 6.2 Was ist eine Pareto-Front?

Angenommen, es gibt zwei Wege:

| Weg | Tage | Kosten |
|---|---|---|
| über Fräserei Nord | 5 | 500 € |
| über Fräserei Süd | 9 | 310 € |

Keiner ist in *allen* Punkten besser: Nord ist schneller, Süd ist günstiger. Beide sind deshalb **gute Kompromisse**. Ein dritter Weg mit 10 Tagen und 600 € wäre dagegen in allem schlechter als Nord. Man sagt, er wird **dominiert**, und er fliegt raus.

> **Pareto-Front** = die Menge aller Lösungen, die von keiner anderen in *allen* Kriterien geschlagen werden.

Benannt ist das nach dem Ökonomen Vilfredo Pareto. Die Bibliothek liefert immer diese Front und keine einzelne „beste“ Lösung. Die Entscheidung („Wollen wir schnell oder günstig?“) bleibt beim Menschen, sie ist aber gut vorbereitet.

### 6.3 Beispiel im Code

```python
import math
from lawvereco import Category, Kpi, NetworkBuilder, pareto_search

RAW, DONE = 0, 1                        # states
WAREHOUSE, NORTH, SOUTH = 0, 1, 2       # locations
states = Category.chain(2)              # raw → done

nb = NetworkBuilder(states, 3)          # 3 locations
#              state  from       to         Kpi(days, euros, reliability, capacity)  tag
nb.transport(RAW,  WAREHOUSE, NORTH,     Kpi(1,  50, 1, math.inf), 0)
nb.transport(RAW,  WAREHOUSE, SOUTH,     Kpi(2,  30, 1, math.inf), 1)
nb.step(RAW, DONE, NORTH,                Kpi(3, 400, 1, math.inf), 2)   # fast, expensive
nb.step(RAW, DONE, SOUTH,                Kpi(5, 250, 1, math.inf), 3)   # slow, cheap
nb.transport(DONE, NORTH, WAREHOUSE,     Kpi(1,  50, 1, math.inf), 4)
nb.transport(DONE, SOUTH, WAREHOUSE,     Kpi(2,  30, 1, math.inf), 5)
net = nb.build()

front = pareto_search(net,
                      [(net.node(RAW, WAREHOUSE), Kpi.unit())],   # start: raw in the warehouse
                      lambda edge: True,                          # all edges allowed
                      16)                                         # at most 16 solutions per node
for c in front.at(net.node(DONE, WAREHOUSE)):                      # goal: done, in the warehouse
    print(c.value.days, "days,", c.value.eur, "€")
```

Ausgabe (sortiert; „Offer“ = Angebot, „days“ = Tage):

```
B) Offer: 5 days, 500 €
B) Offer: 9 days, 310 €
```

Die letzte Zahl bei jeder Kante (0, 1, 2, …) ist eine frei wählbare **Markierung** (`tag`). Damit findest du später heraus, welche deiner Fachdaten zu einer Kante gehören.

### 6.4 Bedingungen (Constraints)

Das dritte Argument von `pareto_search` ist eine Funktion, die für jede Kante `True` (erlaubt) oder `False` (verboten) liefert. Damit formulierst du Regeln wie

- „Dieser Partner hat kein Zertifikat EN 9100“,
- „Zwischen diesen beiden Partnern gibt es keine Geheimhaltungsvereinbarung (NDA)“,
- „Dual-Use-Teile dürfen die EU nicht verlassen“.

### 6.5 Rechenregel austauschen: der kürzeste Weg als Spezialfall

Ersetzt man `Kpi` durch `Tropical` (eine einzige Zahl, z. B. nur die Tage, die addiert werden), dann liefert *dieselbe* Suche genau **einen** Weg: den kürzesten. Der bekannte „kürzeste Weg“ (wie im Navi) ist also ein Spezialfall des allgemeineren Verfahrens.

```
B) Shortest path: 5 days
```

### 6.6 Mehrere Teile kombinieren

Besteht ein Produkt aus mehreren Teilen (Stückliste), sucht man zuerst für jedes Teil die Pareto-Front. Danach kombiniert `combine` je eine Variante pro Teil und behält wieder nur die guten Kompromisse. Für parallel gefertigte Teile gilt die Regel „nebeneinander“ (`par`): Die Zeit ist das **Maximum**, die Kosten werden **addiert**.

---

## 7. Mehrere Aufträge, begrenzte Maschinen: Kapazitätsplanung

### 7.1 Das Problem

Die Pareto-Suche schaut jeden Auftrag **für sich allein** an. In Wirklichkeit konkurrieren aber mehrere Aufträge um dieselben Maschinen. Wählt jeder Auftrag seinen „schnellsten“ Weg, stehen am Ende alle bei derselben Maschine Schlange und werden zu spät fertig.

### 7.2 Das Modell

| Begriff | Bedeutung | Beispiel |
|---|---|---|
| **Ressource** | Maschinengruppe mit einer Kapazität pro Tag | „Fräse Nord: 1 Maschinentag pro Tag“ |
| **Reservierung** | bereits belegte Kapazität | „Autoklav Tag 3–10 in Wartung“ |
| **Auftrag** | hat einen Termin und eine Strafe pro Tag Verspätung | „Termin Tag 20, 2.000 € pro Tag“ |
| **Option** | eine Lieferalternative mit festen Kosten | ein Angebot aus der Pareto-Front |
| **Operation** | ein Arbeitsschritt einer Option: erst warten (`delay`), dann Arbeit auf einer Ressource (`units`) | „2 Tage Transport, dann 3,5 Maschinentage Fräsen“ |

**Das Wasserglas-Modell:** Stell dir die Kapazität jedes Tages als Glas vor. Ein Auftrag gießt seine Arbeit hinein. Ist das Glas eines Tages voll, läuft der Rest in den nächsten Tag über. So entstehen Wartezeiten ganz von selbst, ohne dass man sie schätzen muss.

**Das Ziel:** Die Summe aus Kosten und Vertragsstrafen soll möglichst klein werden. Wer gar nicht liefern kann, wird mit einer (hohen) Ablehnungsstrafe bewertet.

### 7.3 Warum ist das schwer?

Bei 5 Aufträgen mit je 8 Angeboten (plus „ablehnen“) und allen Reihenfolgen gibt es

$$ 5! \cdot 9^5 = 120 \cdot 59\,049 \approx 7{,}1 \text{ Millionen} $$

Möglichkeiten. Bei 20 Aufträgen wären es mehr, als ein Computer je durchprobieren könnte. Fachleute nennen solche Probleme **NP-schwer**.

lawvereco löst es deshalb mit einer **Heuristik**, also einem cleveren Näherungsverfahren:

1. **Vier Startlösungen** werden erzeugt:
   - „dringendster Auftrag zuerst“ in drei Varianten: jeweils das aktuell beste, das günstigste oder das schnellste Angebot,
   - „Regret“: Zuerst kommt der Auftrag, der am meisten verlieren würde, wenn er sein Wunschangebot nicht bekommt.
2. Jede Startlösung wird durch **lokale Suche** verbessert. Dabei werden kleine Änderungen ausprobiert, und jede Verbesserung wird behalten:
   - das Angebot eines Auftrags wechseln,
   - zwei Aufträge in der Reihenfolge tauschen,
   - einen Auftrag verschieben und dabei gleichzeitig sein Angebot wechseln.
3. Die beste der vier Lösungen gewinnt.

Zwei Kniffe halten das schnell. Ein Zug ändert den Plan immer erst ab einer bestimmten Stelle der Reihenfolge, deshalb merkt sich der Planer Zwischenstände und rechnet nur den Rest neu. Außerdem schauen Tausch- und Verschiebezüge nur bis zu 10 Plätze weit. Auf zufälligen Testinstanzen mit 8 Optionen pro Auftrag braucht die Rust-Version etwa 0,1 s für 20 Aufträge, 0,5 s für 40, 1,7 s für 80 und 11 s für 160 (`cargo run --release --example scaling`). Mit `solve_with_budget(runden, max_bewertungen)` lässt sich die Laufzeit deckeln; das Ergebnis ist dann immer noch ein gültiger, eventuell etwas schlechterer Plan.

Für **kleine** Probleme gibt es zusätzlich `solve_exact`, das wirklich alle Möglichkeiten durchprobiert. Damit lässt sich die Heuristik überprüfen. Die mitgelieferten Tests machen genau das.

### 7.4 Beispiel: zwei Aufträge, eine Fräse

```python
from lawvereco import NO_RES, Planner

p = Planner(30)                       # planning horizon: 30 days
mill = p.resource(1.0)                # 1 machine-day per day

x = p.order(0, 4, 100, 99999)         # order X: from day 0, due day 4, €100 per day late
ox = p.option(x, 1000)                #   only option: costs €1000
p.op(ox, mill, 4, 0)                  #   needs 4 machine-days on the mill

y = p.order(0, 5, 500, 99999)         # order Y: due day 5, €500 per day late
oy = p.option(y, 800)                 #   option 1: own mill, €800
p.op(oy, mill, 3, 0)                  #     3 machine-days
oy_ext = p.option(y, 1500)            #   option 2: external supplier, €1500
p.op(oy_ext, NO_RES, 0, 4)            #     4 days waiting, no machine needed

plan = p.solve(20)                    # at most 20 improvement rounds
```

Ausgabe („own mill“ = eigene Fräse, „late by“ = Verspätung):

```
C) Order X: own mill, finished on day 7, late by 3 days
C) Order Y: own mill, finished on day 3, late by 0 days
C) Total cost incl. penalties: 2100 €
```

**Nachrechnen:** Y kommt zuerst auf die Fräse (Tag 0–3), danach X (Tag 3–7). X ist 3 Tage zu spät und kostet 3 · 100 € = 300 € Strafe. Insgesamt sind das 1000 + 800 + 300 = 2100 €. Die Alternativen sind teurer:

- **Y extern:** 1000 + 1500 = 2500 €.
- **Erst X, dann Y:** Y wäre 2 Tage zu spät, das kostet 1000 + 800 + 1000 = 2800 €.

Es lohnt sich also, den Auftrag mit der kleineren Strafe warten zu lassen.

> **Wichtig:** Die Operationen einer Option müssen **direkt nach** `option(...)` angelegt werden, bevor die nächste Option beginnt.

---

## 8. Installation und erste Schritte in allen fünf Sprachen

Alle fünf Versionen haben denselben Aufbau, dieselben Funktionen und liefern bei den Beispielen **zeichengleich dieselbe Ausgabe**. Wähle die Sprache, die du kennst.

| Sprache | Voraussetzung | Tests | Schnellstart | Großes Beispiel |
|---|---|---|---|---|
| Python | Python ≥ 3.10 | `cd python && python3 -m unittest discover -s tests` | `python3 examples/quickstart.py` | `python3 examples/bike.py` |
| PHP | PHP ≥ 8.2 (Beispiele: 8.3, mbstring) | `cd php && php tests/run.php` | `php examples/quickstart.php` | `php examples/bike.php` |
| Go | Go ≥ 1.22 | `cd go && go test ./...` | `go run ./examples/quickstart` | `go run ./examples/bike` |
| C# | .NET 8 SDK | `cd csharp && dotnet run --project Tests` | `dotnet run --project Quickstart` | `dotnet run --project Bike` |
| Rust | Rust ≥ 1.85 (Edition 2024) | `cd rust && cargo test` | `cargo run --example quickstart` | `cargo run --release --example bike` |

Keine Version braucht externe Pakete. Einbinden in eigene Projekte:

- **Python:** Ordner `python/lawvereco` ins Projekt kopieren oder `pip install ./python`, dann `from lawvereco import …`.
- **PHP:** `require 'php/src/autoload.php';` oder per Composer (`composer.json` liegt bei), dann `use Lawvereco\…;`.
- **Go:** Modul `github.com/NickDinges/lawvereco/go` (Pfad in `go/go.mod` an das eigene Repository anpassen).
- **C#:** Projektverweis auf `csharp/Lawvereco/Lawvereco.csproj`, dann `using Lawvereco;`.
- **Rust:** `lawvereco = { path = "rust" }` in `Cargo.toml`, dann `use lawvereco::…;`.

### Namensunterschiede zwischen den Sprachen

Die Funktionen heißen überall gleich, nur in der jeweils üblichen Schreibweise:

| Python / Rust | PHP | Go | C# |
|---|---|---|---|
| `pareto_search` | `Solve::paretoSearch` | `ParetoSearch` | `Solve.ParetoSearch` |
| `Builder` | `Builder` | `NewBuilder(…)` | `Category.Builder` |
| `planner.order(…)` | `$p->order(…)` | `p.Order(…)` | `p.Order(…)` |
| `planner.option(…)` | `$p->option(…)` | `p.Option(…)` | `p.Option(…)` |
| `planner.op(…)` | `$p->op(…)` | `p.Op(…)` | `p.Op(…)` |
| `NO_RES` | `Planner::NO_RES` | `NoRes` | `Planner.NoRes` |
| abgelehnt: `None` | `null` | `Rejected` (−1) | `null` |
| Fehler: `CategoryError` | `CategoryException` | `error`-Rückgabewert | `CategoryException` |

---

## 9. Das große Beispiel: ein Fahrradrahmen

Das Beispiel `bike` spielt ein realistisches Szenario durch. **Alle Partner, Preise und Zeiten darin sind erfunden; die Partner heißen einfach Alpha bis Eta.**

**Produkt:** 20 Fahrradrahmen. Jeder Rahmen besteht aus

- 1 Hauptrohr (entweder CFK laminiert oder Aluminium gefräst und eloxiert),
- 2 Ausfallenden aus Aluminium (englisch *dropouts*, sie halten das Hinterrad),
- dazu wird einmalig eine Klebevorrichtung gebraucht (3D-gedruckt oder gefräst).

Am Ende wird geklebt (Montage) und zum Kunden versandt.

**Die Pipeline in 7 Schritten:**

| Schritt | Was passiert | Wo im Code |
|---|---|---|
| 1 Kandidaten suchen | Pareto-Suche je Teil | `pareto_search` |
| 2 Verfügbarkeit | Auslastung der Partner verlängert die Zeit | Funktion `kpi` |
| 3 Übergaben | Weitergabe nur zwischen Partnern mit NDA | Funktion `check` |
| 4 Zonen | Der Kunde verlangt Fertigung nur in der EU für Rohr und Ausfallenden | Funktion `check` |
| 5 Bepreisen | Rüstkosten werden addiert | `Kpi.cost(setup)` |
| 6 Kombinieren | Teile zusammenführen, gemeinsame Sendungen nur einmal zahlen | `combine`, `savings` |
| 7 Kapazitätsplanung | 5 Aufträge teilen sich die Maschinen | `Planner` |

**So liest du die (englische) Ausgabe:**

1. **Type check:** Die Bibliothek lehnt „Eloxieren nach Prüfen“ ab.
2. **Constraints:** Für jedes Teil steht da, wie viele Möglichkeiten aus welchem Grund wegfallen: *capability* (Fähigkeit), *certificate* (Zertifikat), *hand-over* (Übergabe), *zone* (Zone). Zum Beispiel fällt „Epsilon Precision“ (Schweiz) wegen der EU-Regel weg, und „Eta Works“ mangels NDA.
3. **Pareto front:** Es bleiben 8 gute Angebote für einen Auftrag, vom schnellsten (CFK-Rohr, 19,2 Tage, 10.430 €) bis zum günstigsten (alles Aluminium von Gamma Machining, 23,6 Tage, 7.580 €).
4. **Step 7:** Fünf Aufträge laufen gleichzeitig.
   - **Naive:** Jeder nimmt sein schnellstes Angebot. Dann stehen alle beim CFK-Partner Schlange, und die Zielfunktion (*objective*) liegt bei 70.470 €.
   - **Planned:** Der Planer verteilt die Aufträge auf verschiedene Partner und kommt auf 57.977 €. Er **spart also rund 12.500 €** und liefert den Eilauftrag (*rush order*) pünktlich.
5. **Utilisation:** Die Liste zeigt die Engpässe, also welche Maschinengruppen in den ersten 30 Tagen am stärksten belegt sind.

**Selbst ausprobieren:** Ändere in `bike.py` etwa den Termin des Eilauftrags oder die Auslastung (`load`) eines Partners und beobachte, wie sich der Plan ändert.

---

## 10. Übersicht aller Funktionen

Schreibweise hier wie in Python.

### Kategorien (`category`)

| Funktion | Bedeutung |
|---|---|
| `Builder()` | neuen Bauplan beginnen |
| `.object()` | Objekt anlegen (Identität entsteht automatisch) |
| `.morphism(a, b)` | Pfeil a → b anlegen |
| `.compose(g, f, h)` | festlegen: g ∘ f = h |
| `.id(a)` | Identitätspfeil von a |
| `.build()` | fertige Kategorie erzeugen |
| `cat.compose(g, f)` | g ∘ f nachschlagen (`None`, wenn nicht definiert) |
| `cat.src(f)`, `cat.dst(f)` | Start- bzw. Zielobjekt eines Pfeils |
| `cat.hom(a, b)` | alle Pfeile von a nach b |
| `cat.out(a)` | alle Pfeile, die bei a starten |
| `cat.verify()` | Gesetze prüfen (Fehler, falls verletzt) |
| `cat.op()` | duale Kategorie (alle Pfeile umgedreht) |
| `Category.product(C, D)` | Produktkategorie C × D |
| `Category.chain(n)` | Kette 0 → 1 → … → n−1 |
| `Functor(C, D, obj, mor)` | Funktor anlegen und prüfen |
| `Functor.identity(C)`, `Functor.compose(G, F)` | Identität, Verkettung G ∘ F |
| `NatTrans(F, G, components)` | natürliche Transformation anlegen und prüfen |
| `NatTrans.vertical(β, α)` | Verkettung β · α |

### Pareto-Suche (`solve`)

| Funktion | Bedeutung |
|---|---|
| `Kpi(days, euros, reliability, capacity)` | Kennzahl mit den Regeln aus Kapitel 2 |
| `Kpi.unit()`, `Kpi.cost(euros)` | „nichts“ bzw. reine Kosten |
| `Tropical(number)` | eine Zahl, addieren, kleiner ist besser |
| `a.seq(b)`, `a.par(b)`, `a.leq(b)` | hintereinander, nebeneinander, „mindestens so gut wie“ |
| `NetworkBuilder(states, locations)` | Netz beginnen |
| `.step(from, to, location, value, tag)` | Prozessschritt (wird gegen Zustände geprüft) |
| `.transport(state, loc_a, loc_b, value, tag)` | Transport |
| `.build()` | Netz fertigstellen |
| `net.node(state, location)` | Knotennummer |
| `pareto_search(net, starts, allowed, max)` | Pareto-Fronten berechnen |
| `fronts.at(node)` | Liste der Lösungen (`value`, `path`) |
| `fronts.truncated()` | wie viele Lösungen wegen `max` verworfen wurden (0 = vollständig) |
| `pareto_insert(list, value, entry)` | Eintrag in eine Front aufnehmen |
| `combine(options, limit, evaluate)` | Stücklisten-Kombinationen |

### Kapazitätsplanung (`plan`)

| Funktion | Bedeutung |
|---|---|
| `Planner(horizon_days)` | neues Planungsproblem |
| `.resource(per_day)` | Ressource anlegen |
| `.reserve(r, from, to, per_day)` | Kapazität sperren (Wartung, Fremdaufträge) |
| `.capacity(r, from, to)` | verfügbare Kapazität |
| `.order(release, due, penalty_per_day, reject_penalty)` | Auftrag anlegen |
| `.option(order, cost)` | Lieferalternative anlegen |
| `.op(option, resource, units, delay, predecessors)` | Arbeitsschritt anlegen (`NO_RES` = keine Maschine) |
| `.evaluate(sequence, choice)` | eine bestimmte Zuordnung bewerten |
| `.solve(rounds)` | Heuristik |
| `.solve_with_budget(rounds, max_evaluations)` | Heuristik mit Laufzeitdeckel |
| `.solve_exact(limit)` | exakte Lösung (nur für kleine Probleme) |
| `plan.objective`, `plan.choice`, `plan.finish` | Ergebnis: Zielwert, gewählte Optionen, Fertigstellung |
| `plan.lateness(p, order)`, `plan.used(r, from, to)` | Verspätung, Auslastung |

---

## 11. Grenzen und typische Fehler

**Bewusste Vereinfachungen:**

- **Zonen- und Exportregeln** im Beispiel sind stark vereinfacht und **keine rechtliche Prüfung**.
- **Zuverlässigkeiten** sind feste Zahlen. Echte Ausfallwahrscheinlichkeiten (Stochastik) sind noch nicht modelliert.
- **Rückkopplungen** (z. B. „Vorrichtung muss erst gedruckt werden“) werden als zusätzliches Teil der Stückliste abgebildet, nicht als echte Schleife.
- **Die Heuristik findet sehr gute, aber nicht garantiert optimale Pläne.** Für kleine Probleme lässt sich mit `solve_exact` nachprüfen.
- **Geschwindigkeit:** Python und PHP sind etwa 10- bis 25-mal langsamer als Rust und Go (gemessen mit dem Beispiel `stress`). Für mehrere hundert Aufträge nimm eine der kompilierten Sprachen oder `solve_with_budget`.

**Häufige Fehlermeldungen:**

| Meldung | Ursache | Lösung |
|---|---|---|
| `missing composite` | Eine Verkettung g ∘ f fehlt. | Mit `compose(g, f, h)` eintragen. |
| `conflict` | Für g ∘ f wurden zwei verschiedene Ergebnisse eingetragen. | Doppelten Eintrag entfernen. |
| `illegal step` | Prozessschritt läuft „rückwärts“ in der Zustandskategorie. | Reihenfolge der Zustände prüfen. |
| `functor composition` / `naturality` | Die Übersetzung ist nicht strukturtreu. | Zuordnung der Pfeile prüfen. |
| `mismatch` beim Planer | Operation gehört nicht zur zuletzt angelegten Option, oder ein Vorgänger stammt aus einer anderen Option. | Operationen direkt nach ihrer Option anlegen. |
| `combination too large` | Zu viele Kombinationen. | Limit erhöhen oder Fronten verkleinern. |

---

## 12. Glossar

| Begriff | Erklärung |
|---|---|
| **Assoziativität** | Die Klammerung ist egal: (h ∘ g) ∘ f = h ∘ (g ∘ f). |
| **Dominiert** | Lösung A dominiert B, wenn A in keinem Kriterium schlechter und in mindestens einem besser ist. |
| **Funktor** | strukturtreue Übersetzung zwischen zwei Kategorien |
| **Heuristik** | Näherungsverfahren, das schnell gute (nicht garantiert beste) Lösungen findet |
| **Identität** | Pfeil „nichts tun“, ändert bei der Verkettung nichts |
| **Kategorie** | Objekte + Pfeile + Verkettung + Identitäten, mit Assoziativitäts- und Identitätsregel |
| **Kpi** | Kennzahlenbündel: Tage, Euro, Zuverlässigkeit, Kapazität |
| **Lokale Suche** | kleine Änderungen ausprobieren und Verbesserungen behalten |
| **Morphismus** | anderes Wort für Pfeil |
| **Natürliche Transformation** | „glatter“ Übergang zwischen zwei Funktoren |
| **NP-schwer** | Problemklasse, für die kein schnelles exaktes Verfahren bekannt ist |
| **Pareto-Front** | alle Lösungen, die von keiner anderen dominiert werden |
| **Ressource** | Maschinengruppe mit begrenzter Kapazität pro Tag |
| **Tropical** | Rechenregel „eine Zahl, addieren, kleiner ist besser“; ergibt den kürzesten Weg |
| **Verkettung (∘)** | Hintereinanderausführung: g ∘ f heißt „erst f, dann g“ |

---

*lawvereco – Copyright (c) 2026 Nick Dinges. Diese Software steht unter der Mozilla Public License 2.0. Den vollständigen Text enthält die Datei `LICENSE`, online ist er unter https://mozilla.org/MPL/2.0/ zu finden.*
