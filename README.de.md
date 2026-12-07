# lawvereco

[![CI](https://github.com/NickDinges/lawvereco/actions/workflows/ci.yml/badge.svg)](https://github.com/NickDinges/lawvereco/actions/workflows/ci.yml)
[![License: MPL 2.0](https://img.shields.io/badge/License-MPL_2.0-brightgreen.svg)](LICENSE)
![Languages](https://img.shields.io/badge/Rust%20·%20Go%20·%20C%23%20·%20Python%20·%20PHP-5%20languages-blue)

**Kategorientheorie, die echte Lieferketten plant.** Ein minimaler, allokationsfreier Kern für Kategorientheorie, ein mehrkriterieller Pareto-Solver und eine Kapazitätsplanung für verteilte Fertigung – fünfmal implementiert, in Rust, Go, C#, Python und PHP, mit byte-identischen Ergebnissen.

*English: [README.md](README.md) · [Live-Demo](https://nickdinges.github.io/lawvereco/demo/) · [Einführung für Einsteiger](docs/EINFUEHRUNG.md) · [Theorie (englisch)](docs/THEORY.md)*

![Pareto-Front des Fahrradrahmen-Beispiels: Lieferzeit gegen Kosten](docs/assets/pareto.svg)

## Warum „lawvereco“?

Gesprochen wird es **„Lawvere & Co.“**. Der Name ist ein Wortspiel mit drei Lesarten:

- **Lawvere & Co.** – 1973 bemerkte der Mathematiker F. William Lawvere, dass sich Entfernungen wie die Pfeile einer Kategorie verhalten: Man kann sie hintereinander ausführen, und dabei werden sie addiert („+“ ist die Verkettung, „≤“ sagt, was besser ist). Jede Rechenregel der Bibliothek – Tage, Euro, Zuverlässigkeit, Kapazität – ist eine kleine Verwandte dieser Idee. Lawvere ist die Inspiration, die Bibliothek ist „seine Idee und Co.“.
- **Co-Design** – der Solver folgt dem monotonen *Co-Design*-Ansatz von Censi und Zardini: Anforderungen und Ressourcen sind geordnet, und die Antwort ist eine Menge Pareto-optimaler Kompromisse statt einer einzelnen Zahl.
- **„co-“** – in der Kategorientheorie bezeichnet die Vorsilbe *co-* die gespiegelte Variante eines Begriffs (Produkt/Koprodukt, Limes/Kolimes). Die Bibliothek kann zu jeder endlichen Kategorie die gespiegelte (duale) Kategorie bilden.

Die ausführliche Fassung steht in [docs/THEORY.md](docs/THEORY.md#why-lawvereco) und am Anfang der [Einführung](docs/EINFUEHRUNG.md).

## Was die Bibliothek kann

| Baustein | Beantwortet die Frage |
|---|---|
| **Kategorien, Funktoren, natürliche Transformationen** | Passen diese Teile zusammen? Die Gesetze werden beim Erzeugen geprüft, eine fehlerhafte Tabelle fällt sofort auf. |
| **Pareto-Suche** (`solve`) | Welche Wege durch ein Netz aus Partnern und Prozessschritten sind bei Zeit, Kosten, Zuverlässigkeit und Kapazität *nicht zu schlagen*? Die Rechenregel ist austauschbar, der kürzeste Weg ist der Spezialfall mit nur einer Zahl. |
| **Kapazitätsplanung** (`plan`) | Mehrere Aufträge konkurrieren um dieselben Maschinen – wer bekommt welches Angebot und wann? Multistart-Heuristik mit lokaler Suche, dazu ein exakter Solver für kleine Fälle. |

## Schnellstart in zehn Zeilen (Python)

```python
from lawvereco import Category, NetworkBuilder, Kpi, pareto_search
INF = float("inf"); RAW, DONE = 0, 1; WH, NORTH, SOUTH = 0, 1, 2

nb = NetworkBuilder(Category.chain(2), 3)                  # states raw → done, 3 locations
nb.transport(RAW, WH, NORTH, Kpi(1, 50, 1, INF), 0);  nb.transport(RAW, WH, SOUTH, Kpi(2, 30, 1, INF), 1)
nb.step(RAW, DONE, NORTH, Kpi(3, 400, 1, INF), 2);    nb.step(RAW, DONE, SOUTH, Kpi(5, 250, 1, INF), 3)
nb.transport(DONE, NORTH, WH, Kpi(1, 50, 1, INF), 4); nb.transport(DONE, SOUTH, WH, Kpi(2, 30, 1, INF), 5)
net = nb.build()
front = pareto_search(net, [(net.node(RAW, WH), Kpi.unit())], lambda e: True, 16)
for c in sorted(front.at(net.node(DONE, WH)), key=lambda c: c.value.days):
    print(f"{c.value.days:.0f} days, {c.value.eur:.0f} €")
```

```
5 days, 500 €
9 days, 310 €
```

Beide Angebote bleiben übrig, weil keines zugleich schneller *und* billiger ist als das andere. Genau das ist eine Pareto-Front.

## Das Hauptbeispiel: 20 Fahrradrahmen, 7 Partner, 5 Aufträge

`bike` geht die ganze Pipeline „erst suchen, dann bepreisen“ durch: typisierte Prozessschritte, Einschränkungen nach Fähigkeit, Zertifikat, NDA und Zone, eine Pareto-Suche je Unterteil, das Kombinieren von Stücklisten mit Versandbündelung und zum Schluss die Kapazitätsplanung über fünf konkurrierende Aufträge. Alle Partner und Zahlen sind erfunden.

- **Ein Auftrag:** 8 Pareto-Angebote, vom schnellsten (CFK-Rohr, 19,2 Tage, 10.430 €) bis zum günstigsten (Aluminium, 23,6 Tage, 7.580 €).
- **Fünf Aufträge gleichzeitig:** Nimmt jeder Auftrag naiv sein schnellstes Angebot, stehen alle beim Carbon-Partner Schlange – Zielfunktion 70.470 €. Die Planung verteilt die Last und erreicht **57.977 €, rund 12.500 € weniger**, und der Eilauftrag ist pünktlich.

Ohne Installation ausprobieren: Die **[Live-Demo](https://nickdinges.github.io/lawvereco/demo/)** führt die Python-Bibliothek direkt im Browser aus (Pyodide). Mit Schiebereglern ändert man einen Liefertermin, die Auslastung von Partnern und eine Nur-EU-Regel.

## Ausführen

| Sprache | Tests | Schnellstart | Hauptbeispiel |
|---|---|---|---|
| Python ≥ 3.10 | `cd python && python3 -m unittest discover -s tests` | `python3 examples/quickstart.py` | `python3 examples/bike.py` |
| PHP ≥ 8.2 | `cd php && php tests/run.php` | `php examples/quickstart.php` | `php examples/bike.php` |
| Go ≥ 1.22 | `cd go && go test ./...` | `go run ./examples/quickstart` | `go run ./examples/bike` |
| C# / .NET 8 | `cd csharp && dotnet run --project Tests` | `dotnet run --project Quickstart` | `dotnet run --project Bike` |
| Rust ≥ 1.85 | `cd rust && cargo test` | `cargo run --example quickstart` | `cargo run --release --example bike` |

Keine externen Abhängigkeiten, in keiner Sprache.

## Design

- **Schnell.** `compose` ist ein Hash-Zugriff in einem flachen Puffer: 3–8 ns in Rust, Go und C#, ohne Allokation. Python und PHP nutzen dasselbe Datenlayout und sind etwa 10- bis 25-mal langsamer, wie bei Interpretern zu erwarten.
- **Wenig Speicherfragmentierung.** Jede Kategorie ist ein zusammenhängender Block `[src | dst | ident | perm | table]`, Netze sind CSR-Arrays, Suchlabels liegen in einer Arena, und die Planung arbeitet mit Undo-Log und Präfix-Schnappschüssen statt mit Kopien.
- **Einfache Schnittstelle.** Objekte, Pfeile, Standorte und Ressourcen sind einfache Ganzzahl-IDs.
- **Geprüfte Mathematik.** Kategoriengesetze, Funktorialität und Natürlichkeit werden beim Erzeugen geprüft; die Gesetze der Rechenregeln (Assoziativität, neutrales Element, Monotonie, laxe Vertauschung) werden mit exakten dyadischen Zufallswerten getestet.

### Skalierung der Kapazitätsplanung (Rust, Zufallsinstanzen, 8 Optionen je Auftrag)

| Aufträge | 20 | 40 | 80 | 160 |
|---|---|---|---|---|
| Zeit | ≈ 0,1 s | ≈ 0,5 s | ≈ 1,7 s | ≈ 11 s |

`cargo run --release --example scaling` misst das nach. `solve_with_budget(rounds, max_evaluations)` begrenzt die Laufzeit und liefert trotzdem einen gültigen Plan.

### Fünf Sprachen, ein Ergebnis

`conformance/run.sh` führt die Beispiele (einschließlich Stresstests mit 24 Aufträgen) in allen fünf Sprachen aus und vergleicht die Ausgabe Byte für Byte mit Referenzdateien. Gleicher Zufallsgenerator, gleiche Regeln bei Gleichstand, gleiche Reihenfolge der Gleitkommarechnung – ein Plan aus einem PHP-Webshop stimmt also mit dem aus einem Rust-Backend überein.

## Einordnung

lawvereco ist bewusst klein. Wer eine vollständige Umgebung für angewandte Kategorientheorie sucht, findet sie in [Catlab.jl](https://github.com/AlgebraicJulia/Catlab.jl); für kategorielle Datenbanken gibt es [CQL](https://categoricaldata.net/), für Ablaufplanung im Industriemaßstab mit Constraint-Programmierung [Google OR-Tools](https://developers.google.com/optimization). lawvereco liegt dazwischen: eine Bibliothek ohne Abhängigkeiten, die sich in bestehenden Rust-, Go-, .NET-, Python- oder PHP-Code einfügt und deren eine durchgehende Idee – geordnete Monoide – vom Kategorienkern bis zur Planung reicht.

## Dokumentation

- [docs/EINFUEHRUNG.md](docs/EINFUEHRUNG.md) – Einführung mit Abiturmathematik (englisch: [INTRODUCTION.md](docs/INTRODUCTION.md))
- [docs/THEORY.md](docs/THEORY.md) – Mathematik, Designentscheidungen, Literatur (englisch)
- Hinweise je Sprache in `rust/`, `go/`, `csharp/`, `python/`, `php/`
- [CONTRIBUTING.md](CONTRIBUTING.md), [CHANGELOG.md](CHANGELOG.md), [SECURITY.md](SECURITY.md)

## Aufbau

```
rust/  go/  csharp/  python/  php/   die fünf Implementierungen, je mit Tests und Beispielen
conformance/                        sprachübergreifender Abgleich gegen Referenzausgaben
demo/                               Browser-Demo (Pyodide) und Builder für die Einzeldatei
docs/                               Anleitungen, Theorie, Abbildungen
```

## Grenzen

- Die Export- und Zonenregeln im Beispiel sind stark vereinfacht und **keine rechtliche Bewertung**.
- Zuverlässigkeiten sind feste Zahlen; stochastische Modelle (Markov-Kategorien) sind noch nicht enthalten.
- Rückkopplungen (traced monoidal categories) werden nicht modelliert; Vorrichtungen gelten als Unterteile.
- Die Planung findet sehr gute Pläne; Optimalität garantiert nur der exakte Solver für kleine Fälle.

## Lizenz

Copyright (c) 2026 Nick Dinges. Lizenziert unter der [Mozilla Public License 2.0](LICENSE). Die Bibliothek darf auch in proprietärer Software verwendet werden; Änderungen *an den Dateien der Bibliothek selbst* müssen unter der MPL 2.0 veröffentlicht werden. Zum Zitieren siehe [CITATION.cff](CITATION.cff).
