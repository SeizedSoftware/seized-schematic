# Zusammenarbeit: Server, Cloud und Web-Viewer

Ein Server für Ihre Organisation speichert Projekte, Artikel und [Stammdaten](glossary.md#master-data) und zeigt Projekte im Webbrowser auch denen, die das Programm nicht haben. Ohne Server teilen Sie Projekte in einem Netzwerkordner. Dieses Kapitel behandelt beides.

## Grundlagen

<a id="ways"></a>
### Drei Wege zu teilen

| Weg | Zweck |
|---|---|
| Projekt in einem Netzwerkordner | mehrere bearbeiten dasselbe Projekt gleichzeitig, siehe [Mehrbenutzerbetrieb](projects.md) |
| Datenverwaltung | Projekte werden hochgeladen und als Kopie geöffnet; Artikel, Bibliotheken und Stammdaten werden geteilt |
| Web-Viewer | andere sehen Seiten im Browser an und kommentieren sie |

<a id="roles"></a>
### Rechte

Ihr Administrator installiert den Server und gibt jedem Mitglied eine Rolle. Was Sie sehen und tun dürfen, hängt von dieser Rolle ab und davon, was mit Ihnen geteilt wurde. Ein Gast kann Projekte im Web-Viewer öffnen. Ein Benutzer kann auch Dokumente und Bilder ansehen. Ein Konstrukteur kann auch hochladen, herunterladen, teilen und löschen.

## Vorgehensweise

<a id="connect"></a>
### Beim Server anmelden

1. Wählen Sie {cmd:data.dashboard} und geben Sie die Adresse des Servers ein. Ihr Administrator nennt sie Ihnen.
2. Klicken Sie auf **Im Browser anmelden**. Das Programm zeigt einen Code, und der Browser öffnet die Seite dafür.
3. Melden Sie sich dort wie gewohnt an und geben Sie den Code ein. Das Programm ist angemeldet.
4. Gehören Sie zu mehreren Organisationen, wählen Sie unter **Organisation wählen** eine aus.

Mit einem Konto des Servers selbst können Sie sich auch unter **Mit E-Mail-Adresse und Passwort** anmelden. **Mit einem Zugriffstoken** ist für Computer ohne Person gedacht.

Verwenden Sie eine Adresse, die mit `https://` beginnt. Bei einer anderen läuft die Anmeldung lesbar durch das Netz, und das Programm warnt Sie.

Das Menüband hat nun die Registerkarte **Online-Dienste** mit einer Schaltfläche für jeden Dienst, den Ihre Rollen enthalten. Die Wolke rechts neben den Registerkarten öffnet die Übersicht: dieselben Dienste, Neuigkeiten und **Abmelden**. Um in einer anderen Organisation zu arbeiten, melden Sie sich ab und wieder an. {cmd:data.cloud} zeigt die Ordner Ihrer Organisation.

<a id="improvement-program"></a>
### Über das Verbesserungsprogramm entscheiden

Nach der ersten Anmeldung fragt das Programm einmal, ob es melden darf, wie es benutzt wird. Bei **Ja** sendet es bei jedem Beenden einen Bericht an den Server Ihrer Firma: welche Befehle und Einstellungen wie oft benutzt werden, Zeiten, wie viele Seiten Projekte haben, die Version, das Betriebssystem und den Bildschirm. Namen, Adressen, Pfade, Texte und Inhalte werden nie gesendet. Bei **Nein** wird nichts gesendet. Sie ändern die Wahl in der Übersicht oder in Ihren Einstellungen auf dem Server unter Datenschutz.

<a id="assistant"></a>
### Den Assistenten fragen

Den Assistenten gibt es, wenn Ihre Organisation ihn eingerichtet hat. Ihre Nachrichten und was er für Sie liest, gehen an den KI-Dienst, den Ihre Organisation gewählt hat. Er kann sich irren: Prüfen Sie, was er sagt.

1. Wählen Sie {cmd:tools.assistant} oder **Assistent…** in der Übersicht, im Datenmanagement oder im Artikelkatalog.
2. Schreiben Sie eine Nachricht oder klicken Sie auf eine der fertigen. Die Eingabetaste sendet sie, Strg+Eingabe beginnt eine neue Zeile.
3. Lesen Sie die Antwort. Die grauen Zeilen nennen die Werkzeuge, mit denen er etwas nachgesehen oder geändert hat.

Er liest, was Ihre Rollen Sie auf dem Server lesen lassen. Im offenen Projekt nimmt er auch Änderungen vor, jede ein Schritt, den Sie rückgängig machen können. Will er viele Objekte löschen, fragt er zuerst: Wählen Sie **Zulassen** oder **Ablehnen**. **Stoppen** beendet eine Antwort.

Ihre Chats stehen links, und nur Sie können sie lesen. **Umbenennen…** und **Löschen…** stehen über den Nachrichten. Dieselben Chats gibt es im Browser auf der Seite `/assistant/` des Servers, wo der Assistent nur liest. Dort geben Administratoren auch den Dienst, das Modell und den Schlüssel ein.

<a id="network-settings"></a>
### Durch einen Proxy kommen

1. Wählen Sie {cmd:tools.network}. Startet das Programm nicht, führen Sie `seized-schematic --network-settings` aus.
2. Wählen Sie unter **Proxy** die Option **Dieser Proxy:** und geben Sie Adresse, Port, Benutzername und Passwort ein. Rechner unter **Ohne den Proxy** werden direkt erreicht.
3. Klicken Sie unter **Verbindung** auf **Test starten**. Bei jeder Adresse, die das Programm verwendet, steht, ob sie erreicht wurde. **Als CSV exportieren…** schreibt das Ergebnis in eine Datei für Ihren Support.
4. Klicken Sie auf **Speichern**.

Unter **Allgemein** finden Sie die Protokolldatei, die TLS-Version und den Browser für die Anmeldung. Das Menü **Einstellungen** exportiert die Einstellungen für andere Computer, ohne das Passwort, und löscht die Anmeldung.

<a id="store-projects"></a>
### Projekte speichern und öffnen

* **Projekt hochladen** speichert eine Kopie des offenen Projekts im gewählten Ordner und ersetzt eine ältere Kopie gleichen Namens. **Dokumente und Bilder entpacken** legt seine Dateien außerdem in eigene Ordner.
* **Projekt öffnen** bei einem gespeicherten Projekt lädt es herunter und öffnet die Kopie. Haben Sie ein Projekt dieses Namens, fragt das Programm, bevor es dieses ersetzt.
* Ein gespeichertes Projekt lässt sich auch für eine ältere Programmversion aufbereiten. Objekte, die die ältere Version nicht kennt, können verloren gehen.

Im Browser öffnen Sie auf der Startseite des Servers die **Datenverwaltung**. Dort legen Sie Ordner an, laden Projekte und Dateien mit **Hochladen…** oder durch Ablegen in einem geöffneten Ordner hoch, sehen PDFs, Bilder und Texte an und verschieben Dinge, indem Sie sie auf einen Ordner ziehen. Ein Projekt aus dem Browser ist eine Sicherung, siehe [Sicherungen](projects.md#backup).

Gespeicherte Projekte werden nicht gemeinsam bearbeitet. Wer zuletzt hochlädt, ersetzt die Kopie auf dem Server.

<a id="share"></a>
### Mit anderen teilen

1. Klicken Sie bei einem Ordner oder Projekt auf **Teilen…**.
2. Fügen Sie Benutzer oder Teams hinzu und wählen Sie **Ansicht**, **Begrenzt** oder **Bearbeiten**.
3. Für Personen außerhalb der Organisation geben Sie die E-Mail-Adresse ein und wählen Sie, ob sie nur ansehen oder auch herunterladen dürfen. Sie bekommen eine Mail mit einem Link.
4. Ein Datum unter **Geteilt bis** beendet die Freigabe. Klicken Sie auf **Anwenden**.

Wer die Benutzer verwaltet, kann für eine Adresse auch **In die Organisation einladen** wählen. Die Person bekommt eine Einladung in die Organisation und eine Mail über das, was Sie teilen.

<a id="publish"></a>
### Ein Projekt im Webbrowser zeigen

{cmd:file.publish_viewer} lädt die Seiten und 3D-Aufbauten des geöffneten Projekts hoch. Im Browser veröffentlichen Sie ein gespeichertes Projekt: Wählen Sie es in der **Datenverwaltung** und klicken Sie auf **Veröffentlichen**. Oder fügen Sie ein Archiv im Viewer selbst hinzu, mit Projekt hinzufügen… oder Neue Version…. Der Server zeichnet dann die Seiten, was eine Weile dauert. Ein erneut veröffentlichtes Projekt bekommt eine neue Version, und alle, mit denen es geteilt ist, erhalten eine E-Mail. Die älteren Versionen bleiben in der Liste oben.

Andere öffnen das Projekt im Browser, suchen und sehen sich die 3D-Aufbauten an. Ein Klick auf ein Betriebsmittel rahmt es ein und nennt die Seiten, auf denen es steht (Umschalt+R). Ein in mehrere Sprachen übersetztes Projekt lässt sich in jeder davon lesen. Ein Klick auf ein 3D-Objekt markiert es und zeigt seinen Namen. Wenn etwas nicht stimmt, zeichnen sie ein Red-Lining: Wählen Sie den roten Stift und ein Werkzeug, zeichnen Sie auf der Seite, und beschreiben Sie es. Eine Datei hängen Sie mit dem Werkzeug für Anhänge an. Beim Status Prüfung erhält der Eigentümer des Projekts eine E-Mail mit einem Link, bei Abgelehnt der Ersteller.

{cmd:view.web_viewer} zeigt das veröffentlichte Projekt mit seinen Red-Linings in einem Fenster des Programms. Dort lesen Sie sie, öffnen Anhänge und setzen den Status. Gezeichnet wird im Browser: Klicken Sie auf **Im Browser öffnen**. Wo das System im Fenster keine Webseiten zeigen kann, steht dort ein Link. Beim ersten Mal melden Sie sich im Fenster an.

Die Red-Linings bleiben im Viewer. Um Kommentare ins Projekt zu bringen, verwenden Sie ein PDF, siehe [Kommentare](pages.md#comments).

<a id="machine-documentation"></a>
### Die Dokumentation einer Maschine führen

Öffnen Sie **Maschinendokumentation** auf der Startseite des Servers. Sie enthält Schaltpläne, Handbücher und Tabellen jeder Maschine, damit der Service sie über den Code am Schaltschrank findet. Administratoren sehen alle Dokumentationen, Konstrukteure ihre eigenen und die mit ihnen geteilten, alle anderen das, was mit ihnen geteilt ist.

1. Klicken Sie auf Dokumentation hinzufügen. Geben Sie die Daten des Typenschilds ein, oder scannen Sie seinen Code. Stattdessen können Sie auch das Archiv einer anderen Dokumentation importieren.
2. Geben Sie ihr einen Namen und einen Standort. Ihre Ordner kommen aus einer Vorlage oder aus einem Ordner auf Ihrem Rechner.
3. Drucken Sie den Aufkleber und bringen Sie ihn an der Maschine an. Wer ihn scannt, öffnet die Dokumentation.
4. Fügen Sie Dateien hinzu. Ein Projektarchiv kommt auch in die Datenverwaltung und öffnet sich im Web-Viewer. Dateien behalten ihre älteren Versionen.

Um ein gespeichertes Projekt aus dem Programm in eine Dokumentation aufzunehmen, öffnen Sie {cmd:data.cloud}, klicken neben ihm auf **Maschinendokumentation…** und wählen, wohin es kommt.

* Teilen gibt Mitgliedern Ihrer Organisation Zugriff auf eine ganze Dokumentation.
* Senden gibt jemandem außerhalb eine Kopie. Sie wartet 30 Tage in dessen Eingang, und Sie können sie zurückrufen, bis sie importiert ist. Geben Sie den Aufkleber weiter, führt er von da an zu dessen Dokumentation, und Ihre erhält einen neuen Code.
* Wer hier ein Projekt löscht, löscht es auch in der Datenverwaltung und im Web-Viewer.

Die Kamera geht nur, wenn der Server über HTTPS erreicht wird. Andernfalls machen Sie ein Bild und laden es hoch.

<a id="account"></a>
### Ihr Konto im Browser

Öffnen Sie die Adresse des Servers im Browser. Wenn Sie eingeladen sind, folgen Sie dem Link in der E-Mail. Registrieren Sie sich mit Ihrer E-Mail-Adresse: Der Server schickt Ihnen einen Code, danach wählen Sie ein Kennwort. Verwendet Ihre Organisation Konten von Microsoft oder Google, melden Sie sich stattdessen mit Ihrem an.

* Die Startseite zeigt die Produkte, in denen Sie eine Rolle haben. Die Glocke nennt Neuigkeiten, zum Beispiel ein Projekt, das für Sie veröffentlicht wurde.
* Das Menü an Ihrem Namen führt zu Ihren Einstellungen und Ihren anderen Organisationen.
* In den Einstellungen unter Anmeldung richten Sie zwei Faktoren mit einer Authentifizierungs-App ein, verknüpfen andere Konten und erstellen Zugriffstoken für Skripte. Bewahren Sie die Wiederherstellungscodes auf: Mit ihnen kommen Sie hinein, wenn Sie das Telefon verlieren.
* Wer die Benutzer verwaltet, lädt unter Benutzerverwaltung Personen ein, gibt jeder eine Rolle in jedem Produkt und fasst sie in Teams zusammen. Eine Rollenvorlage gibt neuen Benutzern ihre Rollen.
* Im Betrachter behält Offline ein Projekt in diesem Browser. Beim Abmelden wird es dort gelöscht.

<a id="cloud-parts"></a>
### Artikel und Stammdaten teilen

* **Als Artikeldatenbank verwenden** macht eine Datenbank auf dem Server zu Ihrer [Artikeldatenbank](parts.md). Eine Kopie liegt auf Ihrem Rechner, sodass Sie ohne Netz arbeiten können. Das Programm meldet, wenn der Server neuere Daten hat oder Ihre Kopie Änderungen zum Hochladen.
* {cmd:data.cloud_master_data} vergleicht Symbolbibliotheken, Formulare, [Schemata](glossary.md#scheme) und andere Stammdaten mit dem Server. Wählen Sie je Eintrag, ob herunter- oder hochgeladen wird.
* **Bibliotheks-Sammlungen** enthalten die Artikel, die Konstrukteure Ihrer Organisation freigegeben haben. Als Artikeldatenbank verwendet ist eine Sammlung schreibgeschützt. Sie wird nur aktualisiert, wenn Sie es verlangen.

<a id="library"></a>
### Die Artikel der Organisation in der Bibliothek führen

Öffnen Sie **Teilebibliothek** auf der Startseite des Servers. Konstrukteure ändern sie, alle anderen sehen, was freigegeben ist.

1. Legen Sie einen Artikel an oder holen Sie Artikel herein: aus einem Artikelpaket oder aus dem Katalogportal. Eine Suche ab fünf Zeichen zeigt auch, was der Katalog hat. Vor einem Import nennt die Seite die Werte, die er ersetzt.
2. Prüfen Sie die als ungültig markierten Artikel. Jeder nennt, was nicht stimmt, zum Beispiel eine unbekannte Einheit.
3. Geben Sie die Artikel frei. Verweist ein Artikel auf nicht freigegebene, nennt die Seite sie, und Sie können alle zusammen freigeben. Wer einen freigegebenen Artikel bearbeitet, macht einen Entwurf, und die anderen behalten die letzte Freigabe bis zur nächsten.
4. Nehmen Sie Artikel in eine Sammlung auf und teilen Sie sie mit allen Benutzern.

Zubehörlisten, Zubehörplatzierungen und Dokumente haben eigene Register und werden genauso freigegeben. In den Einstellungen wählen Sie das Dezimaltrennzeichen und welche Eigenschaften die Artikelliste zeigt.

Um im Programm mit einer Sammlung zu arbeiten, öffnen Sie {cmd:data.cloud} und klicken neben ihr auf **Als Artikeldatenbank verwenden**. Wählen Sie das Verzeichnisschema, das die Makros ihrer Artikel aufnimmt. Ein gleichnamiges Makro wird dort überschrieben, deshalb können Sie auch ein neues Schema mit eigenen Verzeichnissen anlegen lassen.

<a id="migrate"></a>
### Eine Bibliothekssammlung in eine Artikeldatenbank übernehmen

**Migrieren…** neben einer Sammlung kopiert ihre Artikel in eine Artikeldatenbank auf dem Server, damit Sie sie dort bearbeiten können. Dafür brauchen Sie die Rolle eines Konstrukteurs.

1. Prüfen Sie die Sammlung und klicken Sie auf **Nächste**.
2. Wählen Sie eine vorhandene Artikeldatenbank oder benennen Sie eine neue.
3. Wählen Sie ein Stammdatenschema, das die Dokumente aufnimmt, oder lassen Sie sie in der Bibliothek.
4. Prüfen Sie die Übersicht und klicken Sie auf **Migrieren**. Von jedem Artikel wird der neueste Stand übernommen, auch von Entwürfen.

## Referenz

<a id="server"></a>
### Für Administratoren

Der Server ist ein eigenes Programm, `seized-server`. Wie man ihn installiert, Benutzer und Token anlegt und Sicherungen macht, steht in `docs/deployment.md` im Quelltext des Programms.

Bevor Sie einen Server aktualisieren, halten Sie ihn an und kopieren Sie seinen ganzen Datenordner an einen sicheren Ort. Die neue Version wandelt die Datenbank beim ersten Start um. Eine ältere Version kann sie danach nicht mehr lesen; nur diese Kopie führt zurück.
