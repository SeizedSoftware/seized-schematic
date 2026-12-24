# KI-Agenten

Ein KI-Agent ist ein Programm außerhalb von Seized Schematic, zum Beispiel ein Programmierassistent oder eine Chat-Anwendung, das über eine Schnittstelle namens MCP an Ihrem offenen Projekt arbeitet. Die Schnittstelle ist aus, bis Sie sie einschalten. Sie bestimmen, was ein Agent darf, und können seine Änderungen prüfen und zurücknehmen.

## Grundlagen

<a id="agent-idea"></a>
### Wie Agenten im Programm arbeiten

Der Agent sieht das Projekt wie Sie: Seiten, Betriebsmittel, Verbindungen und Meldungen. Was er ändert, erscheint sofort auf Ihrem Bildschirm. Jeder Aufruf ist ein Schritt zum Rückgängigmachen und trägt den Namen des Agenten.

Das Programm selbst enthält keine KI und sendet nichts, außer Ihre Organisation hat [den Assistenten](collaboration.md#assistant) eingerichtet. Was der Agent liest, geht aber an den Dienst, den der Agent benutzt. Klären Sie, ob Ihr Projekt dorthin darf, bevor Sie einen verbinden.

<a id="agent-rights"></a>
### Was ein Agent darf

| Profil | Der Agent darf |
|---|---|
| `read` | das Projekt lesen |
| `edit` | auch das offene Projekt ändern |
| `files` | auch Dateien im Ordner des Projekts schreiben |
| `external` | auch über das Projekt hinaus wirken: andere Dateien, E-Mail, Programme, Netzwerk |

Ein neuer Client erhält `edit`. Ein Agent kann weder seine Rechte noch die Einstellungen ändern.

## Vorgehensweise

<a id="agent-connect"></a>
### Einen Agenten verbinden

1. Öffnen Sie in den Einstellungen die Seite **KI-Agenten (MCP)** und schalten Sie **MCP-Server betreiben** ein.
2. Geben Sie einen Namen für den Client ein und klicken Sie auf **Token erzeugen**. Das Token wird einmal angezeigt. Kopieren Sie es: Die Einstellungen behalten nur einen Hash, aus dem es niemand lesen kann.
3. Geben Sie im Agenten die Adresse aus der Statusleiste ein, zum Beispiel `http://127.0.0.1:50123/mcp`, und das Token.

Viele Agenten können das Programm selbst starten. Der Befehl dafür ist `seized-schematic --mcp project.ssch`.

Um einem Client den Zugang zu entziehen, löschen Sie seine Zeile in der Liste der Token.

<a id="agent-request"></a>
### Eine Anfrage beantworten

Will ein Agent viele Objekte löschen, Dateien ersetzen oder das offene Projekt verlassen, fragt ein Fenster Sie zuerst. **Zulassen** führt es aus, **Ablehnen** antwortet dem Agenten mit einem Fehler. Ein Fenster mit Fortschrittsbalken zeigt längere Arbeiten, die Sie abbrechen können.

**Agenten stoppen** in der Statusleiste beendet alle Sitzungen sofort.

<a id="agent-sessions"></a>
### Sehen, wer verbunden ist

1. Klicken Sie in der Statusleiste auf den MCP-Eintrag.
2. Die Liste nennt jeden verbundenen Agenten, sein Programm, sein Profil und seinen letzten Aufruf. Klicken Sie auf die Seite, um zu sehen, woran er gearbeitet hat.
3. Schalten Sie **Folgen** ein, und das Programm öffnet die Seiten, an denen der Agent arbeitet.
4. **Sitzung beenden** trennt einen Agenten. Soll er draußen bleiben, löschen Sie auch sein Token.

<a id="agent-review"></a>
### Die Änderungen eines Agenten prüfen

1. Klicken Sie in der Statusleiste auf **Änderungen der Agenten prüfen**.
2. Wählen Sie den Prüfpunkt, ab dem Sie prüfen. Agenten setzen Prüfpunkte vor größeren Arbeiten; der neueste ist zuerst gewählt.
3. Die Liste nennt jeden Schritt seit diesem Prüfpunkt und wie viele Objekte er geändert hat.
4. **Übernehmen** behält einen Schritt, **Verwerfen** nimmt ihn zurück. **Alle annehmen** und **Alle verwerfen** entscheiden über die ganze Liste.

Ein verworfener Schritt nimmt die späteren Schritte der Agenten mit, die darauf aufbauen, zum Beispiel eine Änderung an einem Betriebsmittel, das der Schritt platziert hatte. Haben Sie selbst auf dem Schritt aufgebaut, verwirft das Programm ihn nicht und nennt Ihren Schritt. Der Agent erfährt, was Sie entschieden haben. **Rückgängig** nimmt ein Verwerfen zurück.

Prüfpunkte werden mit dem Projekt gespeichert. Die Rückgängig-Liste zeigt sie zwischen den Schritten.

## Referenz

<a id="agent-log"></a>
### Das Protokoll

Jeder Aufruf wird in `agent-audit.jsonl` im Ordner des Projekts geschrieben: Zeit, Client, Werkzeug, Argumente, Ergebnis und Rückgängig-Schritt. Der Befehl `mcp.export_audit` schreibt es als CSV-Datei, aus einem Skript oder auf der Befehlszeile.
