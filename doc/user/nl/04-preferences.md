---
description: "De voorkeuren van Girens: hoe het eruitziet, hoe het afspeelt en welke accounts aangemeld zijn."
---

# Voorkeuren

**Voorkeuren**, onderaan de lijst links, is waar je Girens instelt. Elke app van Girens heeft dezelfde groepen, in dezelfde volgorde; elk toont alleen wat er op dat apparaat en bij die server is.

![De voorkeuren in een browser](../images/nl/settings.png)

- **Afspelen**
    - **Media afspelen zoals ze zijn**: de server stuurt een bestand zoals het is, zonder het eerst om te zetten. Dat geeft het beste beeld en geluid. Girens bekijkt elk bestand eerst: wat dit apparaat er niet van afspeelt, bijvoorbeeld alleen het geluid, wordt omgezet, en de rest blijft zoals het is. In een browser, op een televisie, op Android met de eigen speler en op Apple-apparaten staat dit aan tot je het uitzet; op Linux en Windows zet je het zelf aan.
    - **Resolutie bij omzetten**: hoe groot het beeld is waarnaar de server omzet, bij een server die de keuze aan jou laat.
    - **Afspelen met de speler van Android** (alleen Android): de speler van het systeem speelt in plaats van die van Girens. Die geeft het beeld rechtstreeks aan het scherm, wat een televisie nodig heeft voor 4K en HDR; een televisie begint er daarom mee. Wat die niet kan afspelen, speelt de speler van Girens alsnog.
    - **Voorkeur voor muziekclips**: heeft een nummer een clip, speel dan die.
    - **Intro’s overslaan**: ga zonder te vragen voorbij de intro van een aflevering.
    - Op Linux en Windows ook of surroundgeluid onbewerkt naar een receiver gaat, en of een video die de server omzet alle kanalen van het geluid houdt in plaats van stereo.
    - **HDR-uitvoer (op proef)** (alleen Windows): tekent het beeld in HDR op een scherm waarop Windows dat toont. Dolby Vision wordt als HDR10 getoond. Het is nog niet op veel schermen geprobeerd; zet het uit als het beeld er verkeerd uitziet.
- **Taal en ondertiteling**: de talen die je het liefst hoort en leest, de meest gewenste eerst, en of ondertiteling wegblijft als je verstaat wat er gesproken wordt. Een Ister-server bewaart dit bij je account, zodat het op elk apparaat hetzelfde is.
- **Slaaptimer** (de apps): pauzeert het afspelen vanzelf, na een tijd of na wat er speelt, ook vanzelf 's nachts.
- **Dit apparaat**: hoe Girens er hier uitziet: licht, donker, of wat je systeem gebruikt. Op een telefoon ook de back-up van je foto's.
- **Delen en apparaten**: wie ziet wat je afspeelt en wie het mag bedienen, en **Je apparaten**: waar je account aangemeld is. Een apparaat kun je een andere naam geven, en een apparaat verwijderen meldt het af.
- **Account**: wie er aangemeld is. Met **Accounts** voeg je een account toe of ga je naar een ander, en **Afmelden** vergeet dit account op dit apparaat, nadat gevraagd is of je het zeker weet.
- **Serverbeheer**: voor wie een Ister-server beheert; zie hieronder.
- **Over**: de versie van Girens, waar je een probleem meldt, en waar de server vandaan heeft wat hij weet.

Wat er op je andere apparaten speelt, om het te bedienen of over te nemen, staat niet bij de voorkeuren: dat heeft een eigen plek, **Nu aan het spelen**. In de apps geldt dat ook voor de downloads.

## Je computer de server laten helpen

Video omzetten is zwaar werk, en een kleine server is er traag in. Girens voor Linux, Windows en een Mac kan een Ister-server de processor van je computer lenen: zet onder **Server** in de voorkeuren, of **Deze computer** in de instellingen op Windows en een Mac, **De server helpen transcoderen** aan. Zolang Girens draait laat de server dan je computer video omzetten, voor jou en voor ieder ander die kijkt.

Beheer je de server, dan doet je computer meteen mee. Anders wacht hij tot iemand die de server beheert je computer toelaat; in de rij staat hoe het ervoor staat. Je computer legt alleen zelf verbindingen, dus het werkt achter elke router, en er wordt niets van je computer gedeeld. Zet het weer uit om je computer eruit te halen.

## Girens op de achtergrond

Zolang Girens een server op je computer draait, of je computer een server helpt, stopt Girens niet als je het venster sluit: anderen zijn misschien aan het kijken. Het venster verdwijnt en Girens blijft draaien, met een pictogram in het systeemvak (Windows en Linux) of de menubalk (een Mac) dat dat laat zien. Klik op Windows of Linux op het pictogram, of kies **Girens openen** in het menu ervan, om het venster terug te halen. **Girens afsluiten en de server stoppen** in dat menu sluit Girens echt af, net als **Afsluiten** in het menu van Girens op Linux en een Mac. Wat er op de computer zelf speelde stopt als het venster sluit; op een Mac speelt muziek door, zoals daar altijd.

Als de server stopt en de computer niet meer helpt, verdwijnt het pictogram en komt een verborgen venster terug.

Op Linux is voor het pictogram een bureaublad met een systeemvak nodig: KDE heeft er een, GNOME heeft er een extensie voor nodig. GNOME toont Girens in plaats daarvan bij de achtergrond-apps, waar je het ook kunt beëindigen.

Wil je dat het venster sluiten Girens afsluit, en de server erbij, zet dan **Op de achtergrond blijven draaien** uit, bij de instellingen van de server of van het helpen.

## Een Ister-server beheren

Wie een Ister-server beheert, vindt onder **Serverbeheer** in de voorkeuren de bibliotheken, de gebruikers en waar de server mee bezig is. De activiteit volgt de server live: het werk van elke node, wat er wordt omgezet en hoe ver dat is, en wat er wacht.

Onder **Computers die meehelpen** staan de computers die zijn toegevoegd om video om te zetten voor de server. Een computer die iemand anders toevoegde wacht daar tot je hem toelaat, en elke computer kan verwijderd worden.

Een server die vertelt wat er misging heeft ook **Diagnose**:

- **Mislukt werk**: wat de server na een paar pogingen heeft opgegeven, met de reden. Probeer het opnieuw wanneer de oorzaak is opgelost, of gooi het weg.
- **Onvolledig in de bibliotheken**: films en series zonder gegevens of afbeeldingen, bestanden die nooit zijn bekeken, en titels die dubbel in een bibliotheek staan. De server kan elk ervan opnieuw proberen.
- **Wat het onderhoud vond**: bestanden waar niets naar verwijst, verdwenen bestanden, en wanneer de nachtelijke taken voor het laatst draaiden.
- **Een bestand**: typ het pad van een bestand zoals de server het ziet om te lezen waarom het wel of niet in een bibliotheek staat, hoe de omzetting ervoor staat, en om de map op verdwenen bestanden te laten controleren. Bij een film of aflevering toont **Bestand op de server…** in het menu hetzelfde.
- **Instellingen van de nodes**: waar elke node werkelijk mee draait en waar elke waarde vandaan komt. Geheimen zijn verborgen.

Vanuit Diagnose kan je ook een map laten controleren op verdwenen bestanden; je kiest hem uit een lijst.

### Meer voor wie de server beheert

- **Details opnieuw ophalen**, in het menu van een film, serie, aflevering, artiest, album of nummer: de server gooit weg wat hij over dat ene item vertelt, met de afbeeldingen, en haalt het opnieuw op.
- **Afbeelding kiezen** neemt ook een eigen afbeelding aan (**Een afbeelding uploaden…**, een JPEG, PNG of WebP van hooguit 20 MB) en, bij een film of aflevering, wat de video toont op een moment dat je noemt (**Uit de video nemen…**). Een afbeelding die je hebt toegevoegd kan je weer verwijderen.
- **Fotomappen**: voor wie elke map van de foto's is: één gebruiker, iedereen of niemand.
- **Naar nieuwe podcastafleveringen zoeken** laat de server bij elke podcast vragen wat er nieuw is.
- **Uploaden** stuurt een map van dit apparaat een bibliotheek in: een serie, een album onder zijn artiest, een map vol artiesten. Kies de map op de server waar het heen gaat, de map die je stuurt, en hoe die op de server heet. **Tonen wat de server zou doen** laat zien wat de server van elk bestand maakt voordat er iets verstuurd wordt, en waar hij de bovenste map voor aanziet; een album dat als artiest verschijnt, zegt je dat je de artiest moet noemen als map waar het onder komt. Bestanden die de server niet zou oppakken worden overgeslagen. Het uploaden gaat door terwijl je iets anders bekijkt, en een verbroken verbinding kost hooguit één stuk.

Bij een Plex- of Jellyfin-server is dit er niet.

## Weergaven

Een bibliotheek met films, series of muziek op een Ister-server heeft **Weergaven**: regels die kiezen wat erbij past, bewaard onder een naam. Films van voor 1980 die je nog niet zag, albums die deze maand zijn toegevoegd, artiesten per genre. Een weergave maak je met dezelfde regels als een afspeellijst op regels, en kan ook artiesten, albums en series tonen. Hij is van jou, en staat op elk apparaat.

Ook de volgorde waarin je een bibliotheek zet bewaart de server, zodat die overal waar je je aanmeldt gelijk is.

## Een fotoalbum delen

Wie een fotoalbum bezit of beheert, kiest onder **Leden** wie er nog meer in zit en wat diegene mag: kijken, ook foto's toevoegen, of ook bepalen wie erin zit. Een album waar iemand anders je in liet heeft **Album verlaten**.
