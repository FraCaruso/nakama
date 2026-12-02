# Piste da validare — nakama `fondamenta` @ 673965e

Record `needs_validation` copiati da `findings.json`, in ordine di priorità suggerita. **Non sono vulnerabilità confermate e non hanno gravità**: per ognuna il percorso nel sorgente è verificato, ma un fatto decisivo (macOS, browser, GitHub) non è osservabile da sorgente né nella sandbox. Le prove vanno fatte dal titolare, solo su macchine, account e dati propri.

## V1. Il PAC di sistema punta a una porta loopback fissa che un altro processo locale può occupare quando il motore non è in ascolto: possibile dirottamento del traffico del Mac

Impronta: `app/SystemProxy.pacURL:pac-su-porta-loopback-fissa-senza-identita-del-motore`

Con il bonding attivo l'app imposta, con privilegi di amministratore, su tutti i servizi di rete del Mac il PAC http://127.0.0.1:1081/proxy.pac. Nulla lega quella porta TCP non privilegiata al motore di nakama: né l'app né il sistema verificano chi risponde. Un processo locale a fiducia inferiore (un altro utente con una sessione sullo stesso Mac, oppure un processo dello stesso utente che non potrebbe da solo cambiare il proxy di sistema) può mettersi in ascolto sulla 1081 quando il motore non lo è, e da lì servire un PAC a propria scelta: in tal caso deciderebbe il proxy usato dalle applicazioni che seguono la configurazione di sistema, potendo leggere e modificare l'HTTP in chiaro, vedere i nomi degli host delle connessioni HTTPS (CONNECT) e bloccarle; il contenuto HTTPS resta protetto da TLS. Finestre viste da sorgente: (1) prima dell'avvio del motore: se la porta è occupata il motore esce, ma l'app accetta come stato del motore qualunque risposta 200 decodificabile su /status, azzera l'avviso e lascia attivare il bonding (l'utente deve comunque inserire la password di amministratore); (2) dopo un'uscita anomala: il PAC viene tolto solo in applicationWillTerminate e solo se la richiesta di password va a buon fine; dopo crash, kill, spegnimento o richiesta annullata resta impostato senza nessuno in ascolto, e non serve alcuna interazione ulteriore dell'utente. Mentre il motore è in ascolto la porta non è occupabile (verificato solo su Linux). Il rischio accettato in docs/STATO.md riguarda chi chiama l'API («disturbo, nessun dato sensibile»); qui la conseguenza ipotizzata — intercettazione del traffico, anche di altri utenti — è più grave e quindi in ambito. Verificata in locale solo la metà del motore (uscita con «Address already in use» e PAC/stato serviti dal processo estraneo); il comportamento dell'app Swift e di macOS è noto solo da sorgente, quindi la raggiungibilità completa da parte del principale a fiducia inferiore è presunta, non dimostrata.

### Causa ipotizzata

Il canale che consegna il PAC a tutto il sistema è una porta TCP loopback fissa (1081) senza alcuna prova di identità del motore: EngineController.refresh accetta qualunque risposta 200 decodificabile (il campo origin non è confrontato), il fallimento del bind del motore viene mascherato da quella risposta, e il PAC non viene revocato quando il motore smette di ascoltare in modo anomalo.

### Traccia

1. `core/src/lib.rs:65` (nakama::run) — Il motore prova a mettersi in ascolto su 127.0.0.1:1081; se un altro processo locale la occupa già il bind fallisce e il motore esce con codice 1 (riprodotto nel sandbox). È qui che lo stato creato dal processo estraneo entra nel percorso.
2. `app/Sources/Nakama/EngineController.swift:103` (EngineController.engineDidExit) — All'uscita del motore l'app prevede di usare «un altro motore già in ascolto sulle porte» e si limita a rilanciarlo; nessun errore viene mostrato finché qualcuno risponde a /status.
3. `app/Sources/Nakama/EngineController.swift:121` (EngineController.refresh) — Qualunque risposta 200 con JSON decodificabile da http://127.0.0.1:1081/status diventa lo stato del motore; engineProblem e restarts vengono azzerati (righe 123-124), senza controllo su origine o processo.
4. `app/Sources/Nakama/EngineController.swift:148` (EngineController.setBonding) — L'utente attiva il bonding; SystemProxy.set chiede la password di amministratore senza indicare chi è in ascolto sulla porta.
5. `app/Sources/Nakama/SystemProxy.swift:68` (SystemProxy.script) — Come amministratore viene impostato su ogni servizio di rete il PAC fisso http://127.0.0.1:1081/proxy.pac: da quel momento chi ascolta sulla porta sceglie il proxy di sistema.

### Evidenze verificate

- `app/Sources/Nakama/SystemProxy.swift:11` — URL del PAC fisso su porta loopback non privilegiata.
- `app/Sources/Nakama/EngineController.swift:120` — Unico controllo sulla risposta di /status: codice 200 e JSON decodificabile; origin (Models.swift:13) non è confrontato con il marker.
- `app/Sources/Nakama/EngineController.swift:63` — Il PAC viene disattivato solo in shutdown() (chiamato da applicationWillTerminate, NakamaApp.swift:13-14) tramite una richiesta di password che può essere annullata o non arrivare mai (crash, kill, spegnimento); il risultato è ignorato.
- `app/Sources/Nakama/EngineController.swift:47` — All'avvio l'app prevede che il PAC possa essere già attivo da una sessione precedente (bondingOn = SystemProxy.isEnabled()).
- `app/Sources/Nakama/NakamaApp.swift:64` — L'interruttore nel menu è disabilitato solo durante l'applicazione del proxy, non quando il motore manca.
- `app/Sources/Nakama/DashboardView.swift:104` — L'interruttore nel pannello richiede solo status != nil, condizione soddisfatta da uno stato finto.
- `core/src/lib.rs:64` — Bind di 1080 e 1081 (righe 64-65) con `?`: se fallisce il motore termina con errore (core/src/main.rs:67), senza alcun segnale distinguibile per l'app. Riprodotto: uscita 1 con «Address already in use» e /proxy.pac servito dal processo estraneo.
- `docs/STATO.md:59` — Rischio accettato dichiarato come «disturbo, nessun dato sensibile» e riferito al chiamante dell'API, non all'identità di chi risponde sulla porta.

### Che cosa blocca la conferma

- Swift e macOS non sono eseguibili su questo host: non è osservabile che l'app accetti il finto /status senza avvisi e che, attivato il bonding, networksetup imposti il PAC (fatto decisivo per la finestra 1).
- Comportamento di macOS non osservabile: se il PAC http://127.0.0.1:1081/proxy.pac impostato con networksetup viene scaricato e applicato per le sessioni di tutti gli utenti, se resta attivo dopo riavvio, e con quale frequenza viene riletto (fatto decisivo per l'impatto e per la finestra 2).
- Raggiungibilità del principale a fiducia inferiore presunta: serve un secondo account con una sessione o un processo attivo sullo stesso Mac (o un processo dello stesso utente in sandbox con permesso di ascolto in rete); da verificare su macOS che possa fare bind su 127.0.0.1:1081 a porta libera e che non possa farlo a motore in ascolto (nel sandbox Linux il secondo bind, anche su 0.0.0.0 con SO_REUSEADDR, fallisce; la semantica BSD è diversa).
- In locale è stata riprodotta solo la metà del motore (uscita con codice 1 e PAC/stato serviti dal processo estraneo): la metà dell'app e di macOS resta non osservata.

### Prova locale

Su un Mac di prova con due account fittizi A (amministratore) e B (standard), senza dati reali. Prova 1: da B avviare un piccolo server su 127.0.0.1:1081 che risponde 200 a /status con un JSON con i campi di EngineStatus e a /proxy.pac con un PAC che indica un proxy di prova locale di B; da A aprire nakama, verificare che il pannello mostri lo stato finto senza avvisi, attivare il bonding; con `scutil --proxy` e una sola richiesta HTTP di prova verso un host fittizio verificare da A che passi dal proxy di B. Prova 2 (separata): attivare il bonding con il motore vero, terminare l'app con `kill -9` (e il motore), verificare con `scutil --proxy` che il PAC resti impostato, poi da B fare bind su 127.0.0.1:1081 e servire il PAC di prova; ripetere il bind da B anche a motore in ascolto per confermare che fallisce. Fermarsi alla prima richiesta di prova instradata e ripristinare con `networksetup -setautoproxystate <servizio> off`.

## V2. Il PAC può restare impostato dopo una chiusura normale dell'app: la revoca dipende da una lettura globale dello stato, non da ciò che l'app ha scritto

Impronta: `app/EngineController.shutdown+SystemProxy.isEnabled:revoca-legata-allo-stato-rilevato-sul-primario-non-a-quello-applicato`

Verificato da sorgente: l'app scrive il PAC di nakama su tutti i servizi di rete abilitati in quel momento, ma non conserva alcun elenco di ciò che ha scritto. L'unico stato è `bondingOn`, ricavato dal testo di `scutil --proxy` (vista globale del sistema) all'avvio e dopo ogni comando riuscito; alla chiusura la revoca parte solo se `bondingOn` è vero, e riguarda i servizi abilitati in quel momento. Se `bondingOn` resta falso mentre il PAC è stato scritto, «Esci» non toglie nulla e l'utente non ha modo di spegnerlo dall'app: `setBonding(false)` esce subito perché lo stato richiesto coincide con quello creduto. Casi: (a) il servizio primario al momento dell'attivazione non è fra quelli scritti (VPN di terze parti, Mac senza rete); (b) la lettura avviene subito dopo lo script e può precedere l'aggiornamento della configurazione di sistema; (c) i comandi sono uniti con `;`, quindi l'esito è quello dell'ultimo servizio: se fallisce solo l'ultimo, i precedenti hanno già il PAC, l'app mostra un errore e non rilegge lo stato (questo passaggio è certo da sorgente, resta da osservare se `networksetup` fallisce davvero su qualche servizio in elenco); (d) un servizio disattivato o una posizione di rete cambiata dopo l'attivazione non riceve mai «off». Conseguenza ipotizzata: il Mac conserva un PAC verso 127.0.0.1:1081 dopo l'uscita, quando nessun motore serve quella porta; un altro utente o processo locale che la occupa potrebbe decidere il proxy del traffico web. Limiti accertati: nessuno dei casi è provocabile da un principale a fiducia inferiore tramite input all'app (servono condizioni di rete o di tempo sul Mac dell'utente); la finestra si chiude al successivo avvio dell'app se il PAC è visibile sul primario (start rilegge lo stato e la chiusura successiva revoca); senza un processo ostile sulla 1081 l'effetto atteso è solo traffico diretto. Che la porta sia fissa e senza identità del motore è materia di un altro candidato; qui la causa è la revoca mancata senza crash né annullamento. Il comportamento reale di macOS è decisivo e non osservabile su questo host (niente Swift né macOS).

### Causa ipotizzata

Manca un registro dello stato applicato: attivazione (servizi abilitati al momento della scrittura), rilevamento (testo globale di `scutil --proxy`, confronto per sottostringa) e revoca (servizi abilitati al momento della revoca, solo se bondingOn) usano tre viste diverse; nel ramo d'errore bondingOn non viene riletto e l'esito dello script è quello del solo ultimo comando.

### Traccia

1. `app/Sources/Nakama/NakamaApp.swift:60` (MenuContent.body) — L'utente del Mac attiva «Bonding attivo» dal menu (stesso percorso dal pannello, DashboardView.swift:98-101). Non è un ingresso di un principale a fiducia inferiore: è l'azione legittima che apre la finestra.
2. `app/Sources/Nakama/EngineController.swift:148` (EngineController.setBonding) — Chiama SystemProxy.set(enabled: true); in caso di errore imposta solo lastError (righe 150-151) e non rilegge lo stato.
3. `app/Sources/Nakama/SystemProxy.swift:72` (SystemProxy.script) — I comandi dei vari servizi sono uniti con `; ` (solo url e stato dello stesso servizio con `&&`, riga 68): applicazione parziale possibile, esito = ultimo servizio.
4. `app/Sources/Nakama/SystemProxy.swift:50` (SystemProxy.isEnabled(scutilOutput:)) — Lo stato è dedotto per sottostringa dal testo di `scutil --proxy`, non dai servizi scritti.
5. `app/Sources/Nakama/EngineController.swift:153` (EngineController.setBonding) — bondingOn = SystemProxy.isEnabled(): può risultare falso anche se il PAC è stato scritto sui servizi.
6. `app/Sources/Nakama/EngineController.swift:62` (EngineController.shutdown) — Alla chiusura la revoca avviene solo se bondingOn è vero: altrimenti il PAC resta sui servizi.

### Evidenze verificate

- `app/Sources/Nakama/SystemProxy.swift:79` — set() scrive su networkServices(), cioè sui servizi abilitati al momento della chiamata; nessun valore viene salvato.
- `app/Sources/Nakama/SystemProxy.swift:40` — parseServices scarta i servizi con prefisso `*` (disattivati): un servizio disattivato dopo l'attivazione non riceve la revoca.
- `app/Sources/Nakama/SystemProxy.swift:45` — isEnabled legge `scutil --proxy`; nessun punto del codice usa `networksetup -getautoproxyurl` per servizio.
- `app/Sources/Nakama/EngineController.swift:47` — All'avvio bondingOn viene dalla stessa lettura globale: un PAC rimasto su un servizio non primario non viene visto né revocato; se invece è visibile, la chiusura successiva lo revoca.
- `app/Sources/Nakama/EngineController.swift:143` — setBonding esce se lo stato richiesto coincide con bondingOn: con bondingOn falso l'utente non può chiedere «off» dall'app.
- `app/Sources/Nakama/EngineController.swift:151` — Ramo d'errore: solo lastError, nessuna rilettura dopo un'applicazione parziale.
- `app/Sources/Nakama/NakamaApp.swift:13` — L'unica revoca automatica è in applicationWillTerminate → shutdown.
- `app/Tests/NakamaTests/NakamaTests.swift:51` — Il test di isEnabled copre solo un dizionario singolo di scutil; nessun test copre attivazione parziale o revoca.

### Che cosa blocca la conferma

- Swift e macOS non sono disponibili su questo host: non è osservabile che cosa restituisce `scutil --proxy` con una VPN di terze parti attiva, senza rete, o subito dopo `networksetup` (casi a e b).
- Non è osservabile da sorgente se `networksetup -setautoproxyurl` fallisce su qualche tipo di servizio presente nell'elenco (caso c) né come tratta i servizi disattivati (caso d).
- Sono fatti di sistema macOS, non verificabili qui: se un PAC impostato da un amministratore vale anche per gli altri utenti del Mac, come si comporta il sistema con un PAC non scaricabile, e se un utente senza privilegi può davvero servire 127.0.0.1:1081 e farsi usare come proxy. Senza questi fatti il passaggio di confine verso un altro principale resta un'ipotesi.

### Prova locale

Su un Mac di prova del titolare, con nakama installato e Bonding spento; annotare prima `networksetup -getautoproxyurl <servizio>` per ogni servizio. Caso A: attivare una VPN di terze parti (oppure spegnere Wi-Fi e staccare i cavi), attivare il Bonding dal menu e inserire la password; osservare se l'interruttore torna su spento senza errore; eseguire `networksetup -getautoproxyurl Wi-Fi`; scegliere «Esci» e ripetere il comando: se dice ancora l'URL di nakama con Enabled: Yes il difetto è confermato. Caso B: con rete normale attivare e spegnere il Bonding dieci volte e annotare se dopo la password l'interruttore resta spento mentre lo stesso comando dice Yes. Caso C: annotare se l'attivazione mostra un errore di networksetup e, in tal caso, controllare gli altri servizi con lo stesso comando. Caso D: attivare il Bonding, disattivare un servizio secondario in Impostazioni › Rete, spegnere il Bonding, riattivare il servizio e controllarlo. Solo se un caso lascia il PAC dopo «Esci»: da un secondo utente di prova senza privilegi avviare un server fittizio su 127.0.0.1:1081 che risponde a /proxy.pac con un PAC che restituisce DIRECT e registra le richieste, e osservare se arriva la richiesta del PAC dal primo utente; fermarsi lì. Al termine ripristinare ogni servizio al valore annotato (`networksetup -setautoproxystate <servizio> off` dove era spento). Nessun traffico verso terzi è necessario.

## V3. Possibile esecuzione di comandi come root tramite il nome di un servizio di rete: l'apostrofo seguito da un segno combinante potrebbe sfuggire al quoting

Impronta: `app/SystemProxy.shellQuote:apostrofo-con-segno-combinante-non-neutralizzato`

SystemProxy.set legge i nomi dei servizi di rete da networksetup -listallnetworkservices, li inserisce in un comando shell protetti solo da shellQuote e lo esegue con «do shell script … with administrator privileges» (root), sia all'attivazione del bonding sia alla chiusura dell'app. shellQuote e appleScriptEscape usano String.replacingOccurrences(of:with:) senza l'opzione .literal. In Swift un apostrofo seguito da un segno combinante (es. U+0301) è un solo Character e la ricerca non letterale di Foundation confronta per sequenze composte: è plausibile, ma qui non osservabile, che quell'apostrofo non venga sostituito. /bin/sh lavora sui byte: in tal caso l'apostrofo chiude l'apice e il resto del nome viene eseguito come root. Verifica indipendente: il codice sorgente citato corrisponde (nessun altro controllo sui nomi tra la lettura e il comando); la sola metà shell è stata riprodotta su un modello del quoting (con sostituzione byte per byte il nome resta un unico argomento, con l'apostrofo combinato lasciato intatto la shell esegue il comando inserito). La metà Swift/Foundation e la possibilità per un principale meno fidato di root di impostare un nome simile restano non dimostrate. Anche se confermato, l'attaccante realistico è un processo che gira già come utente amministratore (o un'app che registra un servizio/VPN) e che ottiene root senza conoscere la password, alla successiva conferma dell'utente nella finestra di sistema; un utente standard, una pagina web o un host remoto non risultano in grado di scegliere il nome. L'ipotesi sul nome di prodotto di un adattatore USB è una congettura senza riscontro nel sorgente.

### Causa ipotizzata

shellQuote e appleScriptEscape neutralizzano i metacaratteri con una sostituzione di stringhe sensibile ai caratteri composti (replacingOccurrences senza .literal) invece che byte per byte o con una lista di caratteri ammessi, e nessun altro controllo valida i nomi dei servizi prima del comando eseguito come amministratore.

### Traccia

1. `app/Sources/Nakama/SystemProxy.swift:34` (SystemProxy.networkServices) — I nomi dei servizi di rete arrivano dall'output di networksetup -listallnetworkservices, senza alcuna validazione dei caratteri.
2. `app/Sources/Nakama/SystemProxy.swift:55` (SystemProxy.shellQuote) — Sostituzione di «'» con replacingOccurrences senza .literal: un apostrofo seguito da un segno combinante potrebbe non essere sostituito.
3. `app/Sources/Nakama/SystemProxy.swift:60` (SystemProxy.appleScriptEscape) — Stessa sostituzione non letterale per «\» e «"» nella stringa AppleScript.
4. `app/Sources/Nakama/SystemProxy.swift:82` (SystemProxy.set) — Il comando composto è eseguito da /bin/sh come root tramite do shell script … with administrator privileges.

### Evidenze verificate

- `app/Sources/Nakama/SystemProxy.swift:55` — Quoting basato su replacingOccurrences(of:with:) senza opzione .literal.
- `app/Sources/Nakama/SystemProxy.swift:66` — Il nome del servizio entra nel comando solo dopo shellQuote; nessuna lista di caratteri ammessi.
- `app/Tests/NakamaTests/NakamaTests.swift:64` — I test coprono solo l'apostrofo semplice; nessun caso con segni combinanti o altri caratteri Unicode.
- `app/Sources/Nakama/EngineController.swift:63` — Lo stesso comando di root viene costruito ed eseguito anche alla chiusura dell'app.

### Che cosa blocca la conferma

- Fatto decisivo non osservabile in questo ambiente (nessun toolchain Swift né macOS; il Foundation di Linux non è comunque quello del bersaglio): se, sulle versioni di macOS supportate dall'app, "x'\u{301}".replacingOccurrences(of: "'", with: "'\\''") lascia invariato l'apostrofo seguito da U+0301. Se lo sostituisce, il candidato è smentito.
- Da osservare su macOS: se networksetup -listallnetworkservices restituisce il nome con il segno combinante intatto (senza normalizzazione o sostituzione) e se un nome simile può essere impostato senza password di amministratore da un principale diverso da root (rinomina del servizio da parte di un utente amministratore secondo la politica di autorizzazione del Mac, descrizione di una VPN scelta da un'app). Se serve già root o la password, non c'è superamento di confine.
- Localmente è stata riprodotta solo la metà shell su un modello del quoting, non sul codice Swift del bersaglio (evidence.txt del verificatore v02: variante B stampa «INIETTATO», variante A no).

### Prova locale

Su un Mac di prova, senza privilegi: (1) aggiungere a NakamaTests un caso che calcola SystemProxy.shellQuote("x'\u{301}; echo INIETTATO; : '\u{301}") e verifica che il risultato contenga la sequenza «'\''» due volte; in alternativa passarlo a /bin/sh -c "printf '%s\n' <risultato>" come utente normale: se compare una riga «INIETTATO» da sola il quoting è aggirabile. Ripetere per appleScriptEscape con «"» e «\» seguiti da U+0301, limitandosi a compilare (non eseguire) lo script con NSAppleScript.compileAndReturnError. (2) Solo se (1) è positivo: su un servizio di rete fittizio e disattivabile, provare da utente amministratore senza sudo `networksetup -renamenetworkservice` con un nome innocuo contenente l'apostrofo combinato e «; /usr/bin/true», annotare se viene chiesta la password, leggere il nome con SystemProxy.networkServices() e ispezionare l'output di SystemProxy.script(enable:services:) senza eseguirlo come amministratore; infine ripristinare il nome originale.

## V4. Con una VPN attiva, il Bonding può far uscire il traffico dei browser dalla linea fisica, fuori dal tunnel

Impronta: `core/src/interfaces.rs:EXCLUDED_PREFIXES+core/src/sys.rs:bind_to_interface:vpn-bypass`

nakama esclude le interfacce di tunnel dalle linee e lega ogni connessione in uscita a un'interfaccia fisica. Quando l'utente attiva il Bonding, il PAC di sistema manda il traffico TCP al proxy su loopback e il motore lo fa uscire da Wi-Fi, Ethernet o iPhone con IP_BOUND_IF, senza consultare la rotta predefinita della VPN. Se macOS applica davvero quel PAC mentre la VPN è attiva e nessun blocco del client VPN lo impedisce, i siti vedono l'indirizzo IP reale e chi osserva la rete locale o il fornitore di accesso vede destinazioni e traffico che l'utente crede nel tunnel. Il percorso nel sorgente è verificato per intero; l'effetto su macOS non è osservabile su questo host. Non c'è un input consegnato da un attaccante: è una riduzione di riservatezza provocata dall'attivazione di una funzione, non dichiarata in README, SECURITY o nell'app. Non rientra nei rischi accettati in docs/STATO.md.

### Causa ipotizzata

EXCLUDED_PREFIXES toglie utun, ipsec, ppp, wg, tun, tap, tailscale e zt dalle linee, e bind_to_interface applica sempre IP_BOUND_IF / IPV6_BOUND_IF con l'indice di un'interfaccia fisica. Nel sorgente non esiste né un controllo che rilevi un tunnel attivo come rotta predefinita né un avviso all'utente, e SystemProxy.set imposta il PAC su ogni servizio elencato da networksetup senza distinguere i servizi VPN.

### Traccia

1. `app/Sources/Nakama/SystemProxy.swift:78` (SystemProxy.set) — L'utente attiva il Bonding: l'app imposta il PAC http://127.0.0.1:1081/proxy.pac su tutti i servizi di rete restituiti da networksetup -listallnetworkservices.
2. `core/src/control.rs:166` (pac) — Il PAC restituisce «PROXY 127.0.0.1:1080; DIRECT» per ogni host non locale: il traffico TCP dei browser entra nel proxy su loopback.
3. `core/src/interfaces.rs:212` (list) — Le interfacce il cui nome inizia con un prefisso di EXCLUDED_PREFIXES (riga 73: utun, tun, tap, wg, tailscale, ipsec, ppp, zt) sono scartate: restano solo linee fisiche.
4. `core/src/engine.rs:359` (Engine::connect) — Ogni connessione verso la destinazione è aperta con sys::connect_via sul bind_target della linea fisica scelta; non esiste un ramo che usi la rotta predefinita del sistema.
5. `core/src/sys.rs:403` (bind_to_interface (macOS)) — IP_BOUND_IF (riga 405: IPV6_BOUND_IF) vincola il socket all'indice dell'interfaccia fisica prima della connect chiamata da connect_via (riga 476).

### Evidenze verificate

- `core/src/interfaces.rs:5` — Commento di modulo: «Esclude loopback, VPN, AirDrop e interfacce virtuali»: l'esclusione delle VPN è voluta.
- `core/src/interfaces.rs:73` — EXCLUDED_PREFIXES contiene utun, tun, tap, wg, tailscale, ipsec, ppp, zt (righe 75-95).
- `core/src/sys.rs:476` — connect_via chiama bind_to_interface su ogni socket in uscita, senza eccezioni.
- `app/Sources/Nakama/SystemProxy.swift:34` — networkServices usa -listallnetworkservices, che su macOS elenca anche i servizi VPN configurati nel sistema: il PAC verrebbe impostato anche su quelli (fatto di macOS non osservato qui).
- `README.md:56` — I limiti noti della v0.1 (righe 56-61) non citano le VPN; l'unica nota di instradamento riguarda il DNS (riga 60). SECURITY.md e docs/STATO.md non ne parlano; in app/Sources non c'è alcun riferimento a VPN o tunnel.

### Che cosa blocca la conferma

- Serve macOS con un client VPN a tunnel completo: su questo host non esistono né macOS né Swift, e il ramo macOS di bind_to_interface non viene nemmeno compilato su Linux.
- Non è osservabile da sorgente se macOS applica il PAC impostato da nakama mentre la VPN è il servizio di rete primario: un client VPN con una propria configurazione proxy può sostituirlo, e in quel caso il traffico non entra nel proxy e la fuga non avviene.
- L'effetto dipende dal client VPN: un blocco pf o l'opzione includeAllNetworks di NetworkExtension può scartare i pacchetti legati all'interfaccia fisica e trasformare la fuga in assenza di rete.

### Prova locale

Nessuna prova locale può decidere: il fatto mancante è il comportamento di macOS. Da sorgente è già verificato che nessun percorso di Engine::connect evita bind_to_interface e che nessun tunnel può diventare una linea senza NAKAMA_INCLUDE.

### Controllo osservato dal titolare

Il titolare, sul proprio Mac e solo con il proprio traffico: 1) con il Bonding spento attivare una VPN a tunnel completo e annotare l'IP pubblico mostrato da un sito di verifica nel browser; 2) eseguire scutil --proxy e annotare se compare un PAC; 3) attivare il Bonding, rieseguire scutil --proxy e ricaricare la pagina: se l'IP diventa quello della linea fisica il traffico esce dal tunnel; 4) ripetere con il blocco di rete (kill switch) della VPN attivo e con una VPN configurata in Impostazioni di Sistema (IKEv2/L2TP); 5) disattivare il Bonding. Se la fuga è osservata, correzione attesa: rilevare un'interfaccia di tunnel con rotta predefinita e rifiutare o avvisare all'attivazione, e in ogni caso dichiararlo nei limiti noti del README.

## V5. Con il Bonding attivo, una pagina web potrebbe raggiungere i dispositivi della rete privata senza i controlli del browser sulla rete locale

Impronta: `core/src/control.rs:pac+core/src/proxy.rs:Target.resolve:private-target-by-name-hidden-from-browser-local-network-checks`

Il PAC decide DIRECT o proxy solo sul testo dell'host: vanno in DIRECT i nomi senza punti, localhost, *.local e i letterali 127.*, 10.*, 192.168.*, 169.254.*. Un nome DNS con un punto che risolve a un indirizzo privato (per esempio un dominio dell'attaccante con record A 192.168.1.1), come pure i letterali 172.16.0.0/12 e 100.64.0.0/10, passa dal proxy. Il proxy risolve il nome sul Mac, rifiuta solo loopback, non specificato, multicast e broadcast, e instrada la destinazione privata sulla linea che la contiene. Il browser vede come controparte solo 127.0.0.1:1080 e non conosce l'indirizzo finale. Se i controlli dei browser sulle richieste da siti pubblici verso la rete locale (permesso «Local Network Access» di Chrome, analogo in Firefox) non si applicano alle richieste inoltrate a un proxy, attivare nakama li rende inefficaci: una pagina pubblica potrebbe inviare richieste a router, NAS e stampanti (alla cieca, o leggendo le risposte con il DNS rebinding) senza richiesta di permesso. Verificato dal verificatore: la metà lato proxy è reale (sorgente riletto; in sandbox una GET attraverso il proxy raggiunge un servizio fittizio in ascolto solo su 10.99.0.1, mentre la destinazione loopback riceve 403). Non verificato: il comportamento del browser, che è il fatto decisivo. Limiti: con Safari, che non ha questi controlli, e con i browser che non li applicano, nakama non aggiunge nulla rispetto alla connessione diretta (stesso resolver, stessa raggiungibilità); l'effetto riguarda solo i browser che usano il proxy di sistema; inoltrare verso reti private è il comportamento consueto dei proxy locali di questa categoria, quindi l'eventuale perdita è una riduzione di una difesa del browser, non un nuovo accesso.

### Causa ipotizzata

La scelta DIRECT/proxy del PAC è testuale e non considera l'indirizzo risolto (core/src/control.rs:161-163), mentre il proxy accetta ogni destinazione privata dopo la risoluzione (core/src/proxy.rs:43-75). La decisione «questa richiesta va alla rete locale» si sposta dal browser al proxy, che non applica alcuna regola equivalente.

### Traccia

1. `core/src/control.rs:161` (pac) — Per un host con un punto che non corrisponde ai modelli testuali (es. r.attaccante.example) nessuna condizione DIRECT è vera: il PAC restituisce «PROXY 127.0.0.1:1080; DIRECT» (riga 166) e il browser invia la richiesta della pagina al proxy.
2. `core/src/proxy.rs:46` (Target::resolve) — Il proxy risolve il nome con il resolver del sistema (to_socket_addrs) e ottiene l'indirizzo scelto da chi controlla il DNS del nome.
3. `core/src/proxy.rs:63` (allowed_destination) — Il filtro esclude solo loopback, non specificato, multicast e broadcast: RFC1918, 100.64/10, link-local e ULA sono ammessi.
4. `core/src/engine.rs:297` (Engine::candidates) — Una destinazione nella sottorete di una linea viene instradata proprio su quella linea.
5. `core/src/proxy.rs:448` (handle_http) — La richiesta HTTP riscritta viene inviata al dispositivo privato e la risposta è inoltrata al browser, che la attribuisce all'origine del nome usato.

### Evidenze verificate

- `core/src/control.rs:161` — Condizioni DIRECT del PAC (righe 161-163): solo confronti testuali sull'host, nessun dnsResolve/isInNet; riletto e osservato anche nel PAC servito dal motore in sandbox.
- `core/src/proxy.rs:63` — allowed_destination ammette le reti private; il test alla riga 683 dichiara 192.168.1.10 consentito. In sandbox: GET http://10.99.0.1:18090/x attraverso il proxy raggiunge il servizio fittizio; la stessa richiesta verso 127.0.0.1 riceve 403.
- `app/Sources/Nakama/SystemProxy.swift:68` — L'app imposta il PAC http://127.0.0.1:1081/proxy.pac (riga 11) come configurazione automatica del proxy su tutti i servizi di rete: vale per i browser che seguono le impostazioni di sistema (solo sorgente, non eseguibile qui).
- `core/src/engine.rs:297` — Instradamento esplicito delle destinazioni locali («stampante, NAS») sulla linea che le contiene.

### Che cosa blocca la conferma

- Fatto decisivo esterno al sorgente: non è osservabile qui se Chrome su macOS (versioni con Local Network Access) e Firefox applicano il permesso per la rete locale a una richiesta inoltrata a un proxy HTTP su 127.0.0.1 quando l'URL usa un nome DNS pubblico che risolve a un indirizzo privato. Se lo applicano comunque, o se il comportamento è identico con e senza Bonding, il candidato cade.
- Nessun browser né macOS nella sandbox, e nessun accesso di rete consentito per consultare la documentazione dei browser: è stata osservata solo la metà del proxy, con destinazione indicata per indirizzo.
- La sandbox non ha DNS e /etc/hosts è in sola lettura: il caso «nome con un punto che risolve a un indirizzo privato» è stabilito solo da sorgente (core/src/proxy.rs:46 e 63), non osservato.

### Prova locale

Con il motore avviato in locale e un resolver di prova (voce in /etc/hosts del tipo «10.99.0.1 dispositivo.prova.example» su una macchina di sviluppo), inviare «GET http://dispositivo.prova.example:18090/ HTTP/1.1» al proxy e verificare che arrivi a un servizio fittizio in ascolto solo sull'indirizzo privato: conferma la sola metà lato proxy per nome. Non risolve il fatto decisivo sul browser.

### Controllo osservato dal titolare

Sul Mac del titolare, solo con dispositivi e dati propri: 1) scegliere un dispositivo di casa con pagina HTTP, es. il router su 192.168.1.1; 2) usare un nome DNS pubblico di prova che risolve a quell'indirizzo (un record A proprio); 3) da una pagina pubblica di prova servita in HTTP (non HTTPS), nella console del browser eseguire fetch('http://<nome>/', {mode:'no-cors'}) e caricare un'immagine da http://<nome>/; se si prova anche da una pagina HTTPS, un blocco per contenuto misto identico a Bonding spento e acceso non vale come smentita; 4) ripetere con il Bonding spento e acceso, in Chrome aggiornato e in Firefox aggiornato. Conferma: a Bonding spento il browser chiede il permesso per la rete locale o blocca, a Bonding acceso la richiesta arriva al router senza richiesta di permesso (visibile dal contatore di connessioni del pannello di nakama o dal registro del router). Smentita: stesso comportamento nei due casi. La prova è di sola lettura e non modifica il dispositivo.

## V6. Il filtro delle destinazioni non esclude gli indirizzi della macchina stessa

Impronta: `core/src/proxy.rs:allowed_destination:own-interface-address-not-filtered`

allowed_destination rifiuta loopback, indirizzo non specificato, multicast e broadcast (anche IPv4 mappato in IPv6), ma non gli indirizzi assegnati alle interfacce della macchina stessa. Riprodotto in modo indipendente su Linux: CONNECT 127.0.0.1:18090 riceve 403, mentre CONNECT 10.99.0.1:18090 (indirizzo della macchina stessa) riceve 200 e raggiunge un servizio fittizio in ascolto su 0.0.0.0, che vede come mittente 10.99.0.1; l'API di controllo (solo 127.0.0.1:1081) resta irraggiungibile (502). Il commento nel sorgente dichiara l'intento opposto. Questo però non dimostra un confine attraversato: un processo locale può già collegarsi direttamente a quegli indirizzi, e anche una pagina web li raggiungerebbe senza il proxy (il passaggio dal PAC per 172.16/12, 100.64/10, IPv6 o nomi DNS non dà alla pagina nulla di dimostrato in più). L'unico guadagno plausibile riguarda `--allow-lan`, che non è il valore predefinito: un host della rete potrebbe raggiungere, con mittente uguale all'IP del Mac, servizi che il firewall del Mac o un controllo sull'indirizzo sorgente gli negherebbero. Questo dipende dal comportamento di macOS (IP_BOUND_IF verso un indirizzo proprio, firewall applicativo), non osservabile qui.

### Causa ipotizzata

allowed_destination confronta l'indirizzo solo con classi fisse e non con gli indirizzi delle interfacce locali che il motore già conosce (interfaces::list).

### Traccia

1. `core/src/proxy.rs:420` (handle_http) — Il client chiede CONNECT (o SOCKS5, riga 233) verso un indirizzo non di loopback della macchina stessa.
2. `core/src/proxy.rs:63` (allowed_destination) — L'indirizzo non è loopback, non specificato, multicast né broadcast: viene accettato.
3. `core/src/engine.rs:359` (Engine::connect) — sys::connect_via apre la connessione verso il servizio locale e il proxy la mette in comunicazione col client.

### Evidenze verificate

- `core/src/proxy.rs:62` — Intento dichiarato: «Il proxy non deve mai fare da ponte verso servizi locali della macchina».
- `core/src/proxy.rs:66` — Il filtro IPv4 esclude solo loopback, non specificato, multicast e broadcast; nessun confronto con gli indirizzi delle interfacce.
- `core/src/control.rs:162` — Il PAC manda in DIRECT solo 127.*, 10.*, 192.168.*, 169.254.*, ::1, *.local e nomi semplici: gli altri indirizzi propri passano dal proxy.
- `core/src/lib.rs:54` — Il proxy ascolta fuori dal loopback solo con `--allow-lan` esplicito: senza, l'unico chiamante è locale e non ottiene nulla che non abbia già.
- `core/src/sys.rs:403` — Su macOS la connessione in uscita è legata all'interfaccia della linea con IP_BOUND_IF / IPV6_BOUND_IF (riga 405); su Linux, dove è stata fatta la prova, il meccanismo è diverso (SO_BINDTODEVICE o bind sull'IP sorgente).

### Che cosa blocca la conferma

- Su macOS la connessione in uscita è legata a un'interfaccia con IP_BOUND_IF / IPV6_BOUND_IF: senza un Mac non è osservabile se una connessione legata a en0 verso un indirizzo dello stesso Mac riesce.
- Non è visibile dal sorgente se il firewall applicativo di macOS (o un servizio che si fida dell'indirizzo sorgente) tratta la connessione aperta dal motore come locale, cioè se con `--allow-lan` un host della rete ottiene più di quanto otterrebbe collegandosi direttamente al Mac.
- La prova locale (Linux, alias 10.99.0.1 su lo con NAKAMA_INCLUDE=lo, client sullo stesso host) dimostra solo l'assenza del controllo, non un principale a fiducia inferiore che supera un confine.

### Prova locale

Su un Mac di prova con il firewall di macOS attivo e impostato per bloccare le connessioni in entrata verso il servizio di prova: avviare `python3 -m http.server 18090` (in ascolto su tutte le interfacce) e il motore con `nakama run --listen <IP-Wi-Fi-del-Mac>:1080 --allow-lan`. Da un secondo dispositivo della stessa rete: (1) `curl http://<IP-Wi-Fi-del-Mac>:18090/` e annotare se il firewall lo blocca; (2) `curl -x http://<IP-Wi-Fi-del-Mac>:1080 http://<IP-Wi-Fi-del-Mac>:18090/`. Il difetto è confermato solo se (1) fallisce e (2) riceve la risposta; se (2) fallisce o (1) riesce comunque, il candidato va respinto. Usare solo il servizio fittizio, nessun servizio reale.

## V7. watch.yml: la issue da sovrascrivere è scelta per titolo, senza verificare che sia del bot

Impronta: `watch.yml:report-issue:selected-by-title-without-author-binding`

Il passo finale di watch.yml cerca tra le issue aperte una che abbia nel titolo il titolo fisso del rapporto e ne sostituisce il corpo; crea una issue propria solo se la ricerca non restituisce nulla. La repository è dichiarata pubblica (docs/STATO.md riga 17) e il workflow non è ancora su main, quindi la issue del bot non esiste ancora: chi apre prima una issue con quel titolo farebbe scrivere il rapporto settimanale dentro una issue di cui è autore. L'autore può poi modificarne il corpo dopo ogni esecuzione (per esempio togliendo la riga della propria copia del codice) e il bot non creerebbe mai una issue propria finché quella resta aperta. L'effetto è limitato all'integrità di un rapporto informativo fatto di dati pubblici: nessun token, nessun dato riservato, nessuna esecuzione di codice; autore e cronologia delle modifiche della issue restano visibili al manutentore. Se la issue estranea viene chiusa, l'esecuzione successiva ne crea una nuova. Verificato da sorgente: righe e descrizioni della traccia sono corrette. Non verificato: che la ricerca ospitata da GitHub restituisca davvero la issue dell'estraneo e, quando esiste già quella del bot, quale delle due venga per prima.

### Causa ipotizzata

La selezione della issue (riga 66) usa solo una ricerca testuale `in:title` tra le issue aperte di qualunque autore e prende il primo risultato; non c'è vincolo sull'autore (`author:app/github-actions`), su un'etichetta che solo i collaboratori possono applicare, né un numero di issue fissato. La riga 68 modifica la issue trovata senza altri controlli.

### Traccia

1. `.github/workflows/watch.yml:65` (passo «Aggiorna la issue di rapporto») — Titolo fisso e pubblico usato come unica chiave di ricerca; chiunque possa aprire issue nella repository pubblica può creare una issue con lo stesso titolo.
2. `.github/workflows/watch.yml:66` (gh issue list --search) — Ricerca `in:title` tra tutte le issue aperte, senza filtro sull'autore o su un'etichetta; si prende `.[0].number`.
3. `.github/workflows/watch.yml:68` (gh issue edit) — Il corpo della issue selezionata è sostituito con report.md usando il GITHUB_TOKEN con `issues: write` (righe 14-16 e 22).

### Evidenze verificate

- `.github/workflows/watch.yml:66` — Nessun qualificatore `author:` né opzioni `--author`/`--label` nella selezione; il primo risultato è accettato così com'è.
- `.github/workflows/watch.yml:68` — Modifica incondizionata della issue trovata; la creazione di una issue propria (riga 70) avviene solo se la ricerca è vuota.
- `docs/STATO.md:17` — La repository è dichiarata pubblica: l'apertura di issue da parte di estranei è il comportamento predefinito, salvo impostazioni non visibili da sorgente.

### Che cosa blocca la conferma

- Il comportamento della ricerca di issue ospitata da GitHub usata da `gh issue list --search` (corrispondenza della frase nel titolo, ordinamento predefinito dei risultati, ritardo di indicizzazione) non è nel sorgente e la sandbox non ha rete: non è osservabile se la issue di un estraneo venga restituita né quale risulti prima quando esiste anche quella del bot. Senza questo fatto resta dimostrabile solo il caso in cui la issue del bot non esiste ancora, e anche quello solo per deduzione.
- Le impostazioni della repository (issue abilitate e aperte al pubblico, limiti di interazione temporanei) non sono visibili da sorgente.
- Il danno dipende da quanto il manutentore si affida al rapporto senza guardare autore e cronologia delle modifiche della issue: è un fatto d'uso, non osservabile localmente. Se il controllo confermasse il percorso, l'effetto resterebbe limitato all'integrità di un rapporto informativo di dati pubblici.

### Prova locale

Solo la logica della shell è riproducibile: eseguire il passo delle righe 63-71 nella sandbox con un finto `gh` sul PATH che a `issue list` risponde con un numero scelto e registra gli argomenti di `issue edit`. Mostra che il numero restituito per primo viene modificato senza altri controlli, ma non dice nulla sul comportamento reale della ricerca di GitHub, che è il fatto decisivo.

### Controllo osservato dal titolare

Controllo osservato dal titolare in una repository di prova propria (non quella reale) con una copia di watch.yml: 1) con un secondo account senza permessi aprire una issue intitolata «Rapporto: dove gira il codice di nakama»; 2) avviare il workflow con workflow_dispatch e guardare se il bot modifica quella issue invece di crearne una propria; 3) ripetere con la issue del bot già esistente e una seconda issue omonima più recente del secondo account, per vedere quale delle due viene scelta; 4) annotare autore e numero della issue modificata. Nessun dato reale, nessuna azione distruttiva; chiudere le issue di prova alla fine.

## V8. watch.yml: il percorso dei file trovati in repo esterne entra senza filtri nel corpo della issue di rapporto

Impronta: `watch.yml:report:external-path-unescaped-markdown`

Il rapporto settimanale scrive in una issue, con l'identità github-actions[bot], il campo `path` di ogni risultato della ricerca nel codice di GitHub per il marker d'origine (costante pubblica). Chi possiede una repository pubblica sceglie quel percorso. Il filtro jq lo interpola in una riga markdown senza neutralizzare a capo e metacaratteri: se GitHub restituisce un percorso con a capo, l'esterno aggiunge al rapporto righe proprie (intestazioni, testo, menzioni, collegamenti automatici `www.`). In locale è stata riprodotta solo la formattazione, con una risposta finta. Restano non osservati i fatti decisivi lato GitHub: che la ricerca indicizzi e restituisca un file con a capo nel nome, e che il secret WATCH_TOKEN sia configurato (oggi è tra le cose da fare: senza, il ramo è saltato). Correzioni al candidato: il payload proposto conteneva `https://` dentro il percorso, che git rifiuta (componente vuoto), quindi link e immagini verso host esterni con schema non sono consegnabili così; `sort -u` riordina e deduplica le righe iniettate, quindi un testo su più righe arriva rimescolato; nome della repo e link alla repo esterna sono già contenuto esterno voluto. Nessun comando eseguito e nessun token esposto: l'effetto massimo ipotizzato è contenuto falso in una issue del bot.

### Causa ipotizzata

Il filtro jq della riga 53 concatena `.path`, controllato da terzi, in markdown senza togliere caratteri di controllo né metacaratteri, e il file risultante è pubblicato tale e quale con `--body-file`.

### Traccia

1. `.github/workflows/watch.yml:52` (job report / passo «Prepara il rapporto») — `gh api -X GET search/code` con il PAT restituisce elementi di repository pubbliche di terzi; `path` è scelto dal proprietario di quella repository. Eseguito solo se SEARCH_TOKEN non è vuoto (riga 48).
2. `.github/workflows/watch.yml:53` (filtro --jq) — `\(.path)` è interpolato nella riga d'elenco senza neutralizzazione; `select` esclude solo la repo stessa.
3. `.github/workflows/watch.yml:54` (sort -u) — Ogni a capo nel percorso diventa una riga indipendente, poi riordinata e deduplicata insieme alle voci legittime.
4. `.github/workflows/watch.yml:60` (redirezione del blocco) — L'output del blocco finisce in report.md.
5. `.github/workflows/watch.yml:68` (passo «Aggiorna la issue di rapporto») — `gh issue edit … --body-file report.md` (oppure `gh issue create`, riga 70) pubblica il contenuto come corpo della issue con il GITHUB_TOKEN che ha `issues: write`.

### Evidenze verificate

- `.github/workflows/watch.yml:53` — Unico punto di formattazione del dato esterno: interpolazione diretta di `.repository.full_name`, `.html_url` e `.path`; solo `.path` ha un insieme di caratteri quasi libero. Riprodotto in sandbox (jq 1.7, risposta finta, nessuna rete): un `path` con a capo produce nel frammento le righe autonome `## Esito verificato dal manutentore` e `Nessuna copia trovata. @utente-finto scarica da www.example.invalid/Nakama.dmg`, ordinate da `sort -u` prima e dopo le voci legittime.
- `.github/workflows/watch.yml:48` — Il ramo di ricerca nel codice gira solo se il secret WATCH_TOKEN è configurato; docs/STATO.md riga 75 lo elenca ancora tra le cose da fare.
- `.github/workflows/watch.yml:25` — Il marker cercato è una costante pubblica: chiunque può inserirla in una propria repository. In sandbox git accetta un file con a capo, `#`, `@` e `www.` nel nome, ma rifiuta un percorso con `//` (`error: Invalid path`).
- `.github/workflows/watch.yml:16` — Il workflow ha `contents: read` (riga 15) e `issues: write` (riga 16): il permesso non limita il contenuto scritto nella issue, ma esclude effetti su codice e rilasci.

### Che cosa blocca la conferma

- Non osservabile da sorgente né in locale: se la ricerca nel codice di GitHub (API REST search/code) indicizza e restituisce nel campo `path` un file il cui nome contiene a capo o altri caratteri di controllo. Senza a capo l'esterno resta dentro la propria riga d'elenco, che contiene già un suo link per progetto; dentro quella riga può comunque mettere menzioni `@` e testo `www.`, la cui resa dipende dai blocchi 2 e 3.
- Il secret WATCH_TOKEN non risulta configurato (docs/STATO.md riga 75): finché manca, il percorso descritto non viene eseguito.
- La resa del corpo della issue su GitHub (intestazioni, collegamenti automatici, notifiche delle menzioni scritte dal bot) è un comportamento del servizio non provato qui; vietato contattare GitHub in questo audit.

### Prova locale

Già fatto e ripetibile senza rete: applicare il filtro della riga 53 con `jq -r` e `sort -u` a una risposta finta con un `path` che contiene a capo (file feasible.json nell'evidenza) e controllare che ogni risultato occupi una sola riga; lo stesso caso serve da test di regressione dopo la correzione (per esempio `.path | gsub("[\u0000-\u001f`]"; "?") | .[0:200]` racchiuso tra backtick, oppure togliere `.path`).

### Controllo osservato dal titolare

Il titolare, con una propria repository pubblica di prova e senza toccare repo altrui: aggiungere un file che contiene il marker e ha un a capo nel nome, attendere l'indicizzazione, poi interrogare a mano `search/code` con il proprio token e guardare il campo `path` restituito. Se il percorso torna con l'a capo, lanciare `watch` con workflow_dispatch e leggere il corpo della issue di rapporto; poi cancellare la repository di prova.

## V9. Plugin di Claude Code abilitato da un marketplace GitHub di terzi senza commit fissato

Impronta: `claude/settings.json:extraKnownMarketplaces:unpinned-third-party-plugin`

Le impostazioni condivise di Claude Code del repository dichiarano un marketplace esterno (nextlevelbuilder/ui-ux-pro-max-skill) senza ref né commit e ne abilitano il plugin ui-ux-pro-max. Chi apre il progetto con Claude Code e accetta la configurazione può caricare contenuto scelto, in quel momento, dal titolare di quel repository di terzi, in sessioni che possono scrivere nel repository ed eseguire comandi locali. La copia della stessa skill tenuta nel repository è invece fissata a un commit: le due scelte sono incoerenti. Il sorgente conferma solo la dichiarazione non fissata. Non mostra alcun principale a fiducia inferiore fra quelli dell'architettura (pagine web, processi locali, autori di PR) capace di influire sul contenuto: serve che il repository di terzi sia malevolo o compromesso, e che il collaboratore accetti l'installazione. Una dipendenza mutabile da sola non è una vulnerabilità: resta da osservare che cosa viene davvero installato ed eseguito.

### Causa ipotizzata

extraKnownMarketplaces punta a nextlevelbuilder/ui-ux-pro-max-skill senza ref né SHA ed enabledPlugins lo attiva a livello di progetto; il contenuto del plugin (skill, ed eventuali hook, comandi o server MCP) non è legato a una revisione verificata, a differenza della copia locale fissata in .claude/skills/SOURCES.md.

### Traccia

1. `.claude/settings.json:6` (extraKnownMarketplaces.ui-ux-pro-max-skill.source) — Sorgente GitHub di terzi dichiarata con il solo nome del repository, senza ref o commit.
2. `.claude/settings.json:11` (enabledPlugins) — Il plugin ui-ux-pro-max di quel marketplace è abilitato per chi usa le impostazioni di progetto.

### Evidenze verificate

- `.claude/settings.json:6` — "repo": "nextlevelbuilder/ui-ux-pro-max-skill": l'oggetto source (righe 4-7) contiene solo source e repo, nessun campo ref o sha.
- `.claude/settings.json:11` — "ui-ux-pro-max@ui-ux-pro-max-skill": true abilita il plugin a livello di progetto.
- `.claude/skills/SOURCES.md:6` — La copia locale della stessa skill è fissata al commit 8dcc92c1970fa40d204dcdcce42bda9862371501; il plugin dichiarato non ha lo stesso vincolo.
- `docs/STATO.md:32` — Il titolare ha dichiarato il plugin di proposito («plugin dichiarato in .claude/settings.json»); la mancanza del commit fissato non compare fra i rischi accettati per la v0.1 (righe 57-63).

### Che cosa blocca la conferma

- Il comportamento di Claude Code non è nel repository: se chiede conferma prima di aggiungere il marketplace e installare il plugin, quale revisione installa, se e quando la aggiorna da solo.
- Il contenuto attuale del plugin remoto non è verificabile senza rete: non è noto se contenga hook, comandi o server MCP eseguibili oltre alla skill. La copia locale al commit fissato contiene solo la skill e i suoi script Python.
- Non è noto se il titolare o altri collaboratori abbiano installato il plugin, né da quale revisione.
- Nessun principale a fiducia inferiore osservabile può modificare il repository di terzi: l'ipotesi richiede che quel repository sia malevolo o compromesso, fatto non dimostrabile da sorgente.

### Controllo osservato dal titolare

Il titolare, sul proprio computer e senza cambiare nulla: aprire il progetto in Claude Code, eseguire /plugin e annotare se ui-ux-pro-max@ui-ux-pro-max-skill risulta installato, da quale origine e commit, e se l'aggiornamento automatico del marketplace è attivo. Poi guardare la cartella installata sotto ~/.claude/plugins e annotare se contiene hook, comandi, agenti o file .mcp.json. Se la revisione non è fissata o ci sono componenti eseguibili: togliere il plugin dalle impostazioni condivise (la copia fissata in .claude/skills basta) oppure fissare il marketplace a un commit verificato. Se il plugin non è installato e contiene solo la skill già copiata, il rischio si riduce a una nota di irrobustimento.
