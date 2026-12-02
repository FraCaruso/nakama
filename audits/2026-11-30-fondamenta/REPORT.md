# Audit di sicurezza completo — nakama, branch `fondamenta`

## 1. Esecuzione

| | |
|---|---|
| Sorgente | commit `673965e41ddfca63385d15a7fd379df9f1ce9a8f` (branch `fondamenta`, albero pulito) |
| Profilo | `standard`, ambito completo: `core/`, `app/`, `scripts/`, `.github/`, `.releaserc.json`, `.gitleaks.toml`, `.claude/settings.json` |
| Budget | nessuno fissato; 52 agenti usati (4 ricognizione, 12 cacciatori in 4 ondate, 6 critici di copertura, 16 verificatori di candidati, 14 verificatori finali dei record) |
| Esecuzione | solo sorgente e prove locali in sandbox: nessuna rete esterna, ambiente vuoto, bersaglio in sola lettura, limiti di CPU/memoria/tempo, dati fittizi. Nessun contatto con GitHub, con servizi esterni o con macchine reali |
| Esecuzioni precedenti | nessuna (primo audit completo). La revisione in modalità guida del 2026-11-30 è stata riverificata come sorgente corrente |
| Stato | **completo**: ogni candidato ha un esito indipendente e ogni record è stato riletto da un secondo verificatore; i due critici conclusivi non hanno trovato lacune |

**Limiti da tenere presenti.** Su questo host non esistono macOS né Swift: l'app SwiftUI e i rami macOS del motore (`IP_BOUND_IF`, `sa_len`, `networksetup`, `scutil`) sono stati esaminati solo da sorgente. Per questo nove piste restano «da validare» sul Mac o su GitHub (sezione 5). La sandbox non ha IPv6. Un audit non esaurisce mai il bersaglio: questo documento descrive ciò che è stato coperto, non l'assenza di altri difetti.

## 2. Quadro generale

Il motore è costruito con cura: zero dipendenze, `unsafe` confinato in un solo file e verificato senza difetti (anche sotto valgrind su Linux), API di controllo che resiste a CSRF e DNS rebinding in tutte le forme provate, filtro del loopback che regge a ogni forma alternativa di indirizzo, CI con token minimi e azioni fissate per SHA. Non è emerso nulla di gravità alta o critica.

I punti deboli stanno in due aree. La prima è il **relay del proxy**, che tratta ogni connessione come un tunnel opaco: ne derivano il difetto più serio (richieste HTTP in chiaro consegnate al server sbagliato) e due difetti di disponibilità. La seconda è il **legame fra l'app e il sistema**: il PAC di sistema punta a una porta fissa che nessuno autentica, e l'app non tiene traccia di ciò che ha scritto nelle impostazioni di rete. Queste ultime sono piste credibili ma non confermabili senza un Mac.

**Raccomandazione:** correggere C1 prima di togliere la PR dalla bozza; C2–C5 e le prove V1–V3 prima della v0.1.0 pubblica.

## 3. Difetti confermati

| Gravità | Titolo | Confine | Risultato osservato |
|---|---|---|---|
| Media | Proxy HTTP in chiaro: le richieste successive sulla stessa connessione finiscono al primo server | Server remoto → traffico http:// di altre origini | Con curl attraverso il proxy, la seconda richiesta (verso un altro host, con cookie fittizio) arriva non riscritta al primo server, che risponde al suo posto. |
| Bassa | Una destinazione scelta dal client del proxy fa segnare come guasta una linea a scelta e sposta il traffico sulle altre | Client del proxy → stato di salute delle linee | Tre CONNECT verso un indirizzo muto nella sottorete di una linea: linea «giù», perdita 100%, peso da 0,667 a 0,033, traffico sull'altra. |
| Bassa | Il relay trattiene slot, thread e descrittori dopo che il client ha chiuso, finché il server remoto non chiude | Server remoto/client → disponibilità del proxy | 10 connessioni abbandonate verso un server muto: +40 descrittori, +10 thread, `active`=10, invariati dopo 26 s. |
| Bassa | Il tetto di 2048 connessioni supera il limite di descrittori: a descrittori esauriti il proxy rifiuta o risponde 200 e chiude, e i cicli di accept girano a vuoto al 100% di CPU | Client del proxy → disponibilità del motore | Con limite di 64 descrittori restano vive 9 connessioni su 2048 dichiarate; le nuove ricevono 200 e chiusura, CPU al 100% senza traffico. |
| Bassa | Il controllo CI «nessuna telemetria» passa anche con un host estraneo: nome che inizia come uno consentito, commento con #[cfg(test)], host senza schema o file Swift in sottocartella | Autore di PR → garanzia «nessuna telemetria» | Quattro varianti con un host estraneo nel codice: lo script esce con 0 («Nessun host remoto non previsto»). |

## 4. Dettaglio dei difetti confermati

### C1. Proxy HTTP in chiaro: le richieste successive sulla stessa connessione finiscono al primo server

**Gravità: Media** (probabilità bassa, impatto media) · fiducia high · impronta `core/src/proxy.rs:handle_http:plain-http-raw-relay-connection-reuse`

Per le richieste http:// il proxy interpreta e riscrive solo la prima intestazione, poi copia i byte nei due sensi senza più leggerli. Chiede `Connection: close` al server ma non lo impone e non tocca la risposta: se il server risponde con keep-alive, la connessione tra client e proxy resta aperta. Un client che la riusa per un'altra origine (cosa normale con un proxy HTTP; osservata con curl 8.5.0) manda la nuova richiesta, con le sue intestazioni e i suoi cookie, al primo server, che la legge e risponde al posto dell'origine vera. Il proxy non risolve nemmeno il nome della seconda origine. Riguarda solo il traffico http:// in chiaro; le connessioni HTTPS (CONNECT) e SOCKS5 non sono coinvolte. Il riuso da parte di Safari, Chrome e delle app macOS non è stato osservato in questa revisione.

**Dove:** `core/src/proxy.rs:411`, `core/src/proxy.rs:389`, `core/src/proxy.rs:450`, `core/src/proxy.rs:470`

**Principale a fiducia inferiore:** Server HTTP remoto raggiunto dal client attraverso il proxy; nessun accesso alla macchina dell'utente né alla sua rete.

**Condizioni:**
- Il client dell'utente fa una richiesta http:// in chiaro verso un server controllato dall'attaccante (pagina visitata, risorsa incorporata in una pagina http, reindirizzamento).
- Il client riusa la connessione al proxy per richieste verso altri host. Osservato con curl 8.5.0; il comportamento di Safari, Chrome e delle app macOS non è stato osservato (nessun macOS disponibile).
- L'origine colpita è raggiunta in chiaro (http://) e non è tra gli host che il PAC manda in DIRECT; le origini HTTPS non sono esposte.

**Riproduzione locale (sandbox, dati fittizi):**
1. Nella sandbox senza rete esterna, compilare il motore con `cargo build --offline --locked` e avviarlo con NAKAMA_INCLUDE=lo: `nakama run --listen 127.0.0.1:11080 --control 127.0.0.1:11081`.
2. Avviare un server di prova su 10.99.0.1:18080 che risponde a ogni richiesta con Content-Length e `Connection: keep-alive` e registra ciò che riceve.
3. Con un solo comando curl, attraverso il proxy, chiedere prima http://10.99.0.1:18080/prima e poi http://vittima.invalid/privato (nome che non esiste), con un cookie fittizio.
4. Come controllo, chiedere http://vittima.invalid/privato da sola su una connessione nuova.
5. Confrontare ciò che il server di prova ha ricevuto e ciò che curl ha stampato.

**Risultato osservato:** Riprodotto dal verificatore. curl segnala `Re-using existing connection with proxy` e stampa `RISPOSTA-ATTACCANTE-1` e poi `RISPOSTA-ATTACCANTE-2` come risposta a http://vittima.invalid/privato. Il server di prova riceve sulla stessa connessione, non riscritta, `GET http://vittima.invalid/privato HTTP/1.1` con `Host: vittima.invalid` e `Cookie: sessione=FITTIZIA-V07`. La stessa richiesta su una connessione nuova riceve 502 dal proxy: il nome non esiste, quindi la seconda risposta è arrivata solo dal primo server. Nota: curl applica l'intestazione -H a entrambe le richieste; il cookie è un valore fittizio.

**Perché questa priorità:** Servono un'origine vittima ancora in chiaro, una richiesta http:// dell'utente verso un server ostile e un client che riusa la connessione al proxy tra host diversi. Il riuso è dimostrato solo con curl; per i browser è atteso ma non osservato. Un server remoto qualsiasi legge richieste e cookie destinati ad altre origini http:// e ne falsifica le risposte. Limitato al traffico in chiaro: HTTPS non è coinvolto.

**Correzione minima:** Nel ramo delle richieste in chiaro di handle_http non affidare la chiusura al server. Soluzione minima: leggere l'intestazione della risposta, togliere `Connection`/`Keep-Alive`, inserire `Connection: close`, inoltrare verso il server solo il corpo dichiarato dalla prima richiesta (Content-Length o chunked) e chiudere la connessione col client alla fine del primo scambio o se il client invia altro. In alternativa, analizzare ogni richiesta successiva e instradarla verso la propria destinazione passando di nuovo da Target::resolve e allowed_destination. Test di regressione: due richieste verso host diversi sulla stessa connessione; la seconda non deve mai arrivare al primo server.

### C2. Una destinazione scelta dal client del proxy fa segnare come guasta una linea a scelta e sposta il traffico sulle altre

**Gravità: Bassa** (probabilità bassa, impatto bassa) · fiducia medium · impronta `core/src/engine.rs:connect:client-target-health-poisoning`

`Engine::connect` registra un fallimento di salute sulla linea (`health.record(None)`) quando la connessione verso la destinazione chiesta dal client scade o risulta irraggiungibile, con lo stesso peso di una sonda fallita. Tre fallimenti consecutivi rendono la linea «giù»: viene esclusa dai candidati finché ne resta un'altra attiva, la perdita sale fino al 100% e il peso scende al 5%. Per una destinazione nella sottorete IPv4 di una linea viene provata solo quella linea, quindi il client sceglie quale linea colpire con un indirizzo muto di quella sottorete. Il rifiuto esplicito (porta chiusa) non incide. Ogni sonda riuscita (una ogni 2 s circa) azzera il contatore, ma richieste contemporanee e ripetute riportano la linea giù per la maggior parte del tempo. Effetto verificato: la linea colpita sparisce dai candidati, l'affinità sticky dei siti associati passa a un'altra linea, lo stato esposto (`up`, perdita) risulta falso; l'altra linea non viene toccata. Non c'è blocco totale: se tutte le linee sono giù si torna a usarle tutte. La consegna da una pagina web (il PAC manda DIRECT solo i letterali 10.*, 192.168.*, 169.254.*, non i nomi né 172.16/12, e il proxy risolve i nomi da sé) è dedotta dal sorgente e non è stata osservata in un browser.

**Dove:** `core/src/proxy.rs:427`, `core/src/proxy.rs:228`, `core/src/engine.rs:297`, `core/src/engine.rs:359`, `core/src/engine.rs:377`

**Principale a fiducia inferiore:** Client del proxy locale che sceglie la destinazione (riprodotto come client TCP del proxy; la pagina web tramite browser è dedotta dal sorgente).

**Condizioni:**
- Il proxy è in uso e un client non fidato può chiedere destinazioni: una pagina web visitata dall'utente (via dedotta dal sorgente, non osservata) oppure un processo locale.
- Per colpire una sola linea serve un indirizzo che non risponde nella sua sottorete (da indovinare, es. 192.168.1.0/24 o 172.20.10.0/28) raggiungibile come letterale non escluso dal PAC o tramite un nome che risolve lì; devono esserci almeno due linee attive perché l'esclusione abbia effetto.
- Servono almeno 3 fallimenti tra una sonda riuscita e la successiva (circa 2 s) e ogni fallimento per timeout matura dopo 4 s: occorrono richieste contemporanee e ripetute per tutta la durata dell'effetto.

**Riproduzione locale (sandbox, dati fittizi):**
1. Copiare core/ nello scratch e aggiungere il test d'integrazione tests/v04_health.rs (motore non modificato).
2. Nella sandbox avviare un listener con backlog 0 e coda piena su 10.99.0.1:19409 (bersaglio muto nella sottorete della linea `lo`).
3. Creare un motore con le linee `lo` (10.99.0.1/24) e `b`, ricordare `banca.it` su `lo` e avviare `proxy::serve` su 127.0.0.1.
4. Inviare al proxy 5 CONNECT verso una porta chiusa (controllo), poi 3 CONNECT contemporanei verso il bersaglio muto, e stampare salute, peso e candidati.
5. Ripetere con 6 e 32 client continui mentre una sonda riuscita simulata azzera il contatore ogni 2 s.

**Risultato osservato:** Prima: lo.is_up=true, peso 0.667, candidati [lo, b], sticky banca.it → lo. Dopo 5 rifiuti (502): nessun cambiamento. Dopo 3 CONNECT verso il bersaglio muto (504 dopo 4.0 s): lo.is_up=false, perdita 100%, peso 0.033, candidati [b], sticky banca.it → b; linea b intatta. Una sonda riuscita riporta lo.is_up=true (perdita 75%, peso 0.227). Con sonde riuscite simulate ogni 2 s: linea giù nel 33% dei campioni con 6 client e nell'87% con 32 client.

**Perché questa priorità:** Per un client del proxy bastano poche richieste ordinarie, ma la via da pagina web non è stata osservata, per colpire una linea precisa va indovinata la sottorete e l'effetto richiede richieste continue contro le sonde che lo annullano ogni 2 s. Degrado temporaneo della scelta della linea e dell'affinità sticky, traffico deviato su un'altra linea (eventualmente a consumo) e stato mostrato falso; nessuna lettura o modifica di dati, nessun blocco totale, ripristino automatico alla prima sonda riuscita dopo la fine delle richieste.

**Correzione minima:** Non registrare in `Health` i fallimenti verso bersagli del client: al più richiedere una sonda immediata della linea verso i bersagli fidati e lasciare che sia quella a decidere, oppure tenere un contatore separato che non incide su `is_up` né sul peso. Test di regressione: tre timeout verso un bersaglio del client non cambiano `is_up`, la perdita né l'ordine dei candidati.

### C3. Il relay trattiene slot, thread e descrittori dopo che il client ha chiuso, finché il server remoto non chiude

**Gravità: Bassa** (probabilità bassa, impatto bassa) · fiducia high · impronta `core/src/proxy.rs:relay:half-close-slot-retention`

Durante il relay non esiste alcun timeout di inattività, nessun keepalive TCP e nessuna chiusura legata all'uscita del client. Quando il client chiude, il thread di upload propaga solo un FIN verso il server e termina; il thread principale resta bloccato in lettura sul server. Un server remoto che non chiude e non invia nulla mantiene occupati a tempo indefinito uno slot dei 2048, un thread, 4 descrittori e il contatore `active` della linea, mentre il client se n'è già andato. La trattenuta è stata riprodotta localmente (10 connessioni abbandonate: +40 descrittori, +10 thread, active=10, invariati dopo 26 s; rilascio solo quando chiude il server). Con il limite di descrittori del motore ridotto a 128, 40 connessioni abbandonate bastano perché ogni nuova connessione legittima riceva il 200 e venga chiusa subito senza dati. Il motore non alza mai il proprio limite di descrittori, quindi il tetto reale è il limite del processo diviso 4, non MAX_CONNECTIONS. NON è stato osservato che una pagina web riesca davvero ad aprire e abbandonare connessioni in questo modo tramite il browser (comportamento del browser e limite di descrittori su macOS sono ipotesi da sorgente): un processo locale può già occupare gli slot direttamente (rischio accettato), quindi il principale rilevante è la pagina web con un proprio server, e la sua raggiungibilità resta presunta. Il contatore `active` gonfiato altera anche il costo della linea nella scelta.

**Dove:** `core/src/proxy.rs:410`, `core/src/proxy.rs:482`, `core/src/proxy.rs:476`, `core/src/proxy.rs:499`

**Principale a fiducia inferiore:** Server remoto scelto dal client del proxy; nella prova il client è un processo locale di test che apre e abbandona connessioni (stand-in della pagina web, non osservata).

**Condizioni:**
- L'utente visita una pagina controllata dall'attaccante mentre il proxy di sistema punta a nakama. Presunto, non osservato: che il browser, annullando le richieste, chiuda il socket verso il proxy e permetta alla pagina di ripetere il ciclo oltre i propri limiti di connessioni contemporanee.
- L'attaccante controlla un server raggiungibile che accetta la connessione e non la chiude né risponde.
- Il numero di connessioni abbandonate necessario per bloccare il proxy è il limite di descrittori del processo diviso 4 (al più 2048 slot); il limite predefinito del motore su macOS non è stato osservato. Nella prova il blocco è stato ottenuto solo con limite ridotto artificialmente a 128.

**Riproduzione locale (sandbox, dati fittizi):**
1. Nella sandbox, compilare il motore in release (`cargo build --offline --locked --release`) e avviarlo con `run --listen 127.0.0.1:18080 --control 127.0.0.1:18081` e NAKAMA_INCLUDE=lo.
2. Avviare due server locali su 10.99.0.1: 19002 che chiude su EOF (controllo) e 19001 che accetta e non chiude mai.
3. Per ciascuno aprire 10 connessioni CONNECT tramite il proxy, leggere il 200 e chiudere subito il client.
4. Leggere fd e thread del motore da /proc e `active` da GET /status dopo 6 s e 26 s; poi far chiudere il server e rileggere.
5. Facoltativo, in scala: avviare il motore con `prlimit --nofile=128`, abbandonare 40 connessioni verso 19001 e tentare un CONNECT legittimo verso un server eco.

**Risultato osservato:** Controllo (server che chiude): fd=5, thread=5, active=0. Server che non chiude: 6 s dopo la chiusura di tutti i client fd=45 (+40, 4 per connessione), thread=15 (+10), active=lo:10; a 26 s invariato (fd=46, thread=16, active=10). Torna a fd=5/thread=5/active=0 solo quando chiude il server remoto. Con limite fd 128 e 40 connessioni abbandonate (fd=124): tre tentativi legittimi ricevono `200 Connection Established` e poi chiusura senza dati; dopo la chiusura del server remoto il servizio riprende (eco 'ping').

**Perché questa priorità:** La trattenuta è certa per ogni connessione abbandonata verso un server muto, ma la consegna da parte di una pagina web tramite browser è presunta e non osservata; servono inoltre visita a una pagina ostile, proxy attivo e centinaia/migliaia di connessioni abbandonate (soglia reale su macOS non osservata). Dimostrata solo la trattenuta di slot/thread/descrittori e, a limite ridotto artificialmente, il rifiuto di fatto delle nuove connessioni del proxy locale; nessuna perdita di riservatezza o integrità; effetto limitato a un solo Mac e recuperabile riavviando il motore o quando il server remoto chiude.

**Correzione minima:** Dare al relay un tempo breve di mezza chiusura e un tempo massimo di inattività: quando una direzione termina, impostare un read timeout breve (es. 30-60 s) sull'altra o chiudere entrambe; impostare un read timeout di inattività (alcuni minuti) sui due socket, trattando la scadenza come chiusura solo se anche l'altra direzione è ferma (oggi `pump` esce su qualunque Err: un download HTTP/1.1 lungo, in cui il client non invia nulla, verrebbe troncato dallo shutdown(Write) del thread di upload alla scadenza). SO_KEEPALIVE è utile solo contro pari scomparsi, non contro un server vivo e muto. Test di regressione: client che chiude contro server muto ⇒ `active` torna a 0 entro il timeout.

### C4. Il tetto di 2048 connessioni supera il limite di descrittori: a descrittori esauriti il proxy rifiuta o risponde 200 e chiude, e i cicli di accept girano a vuoto al 100% di CPU

**Gravità: Bassa** (probabilità bassa, impatto media) · fiducia medium · impronta `core/src/proxy.rs:serve:connection-cap-above-fd-limit`

Ogni connessione in relay con entrambe le direzioni vive tiene 6 descrittori (client, upstream, due cloni per il thread di upload, due cloni `wake_*`), quindi MAX_CONNECTIONS=2048 richiederebbe oltre 12000 descrittori; il motore non legge né alza RLIMIT_NOFILE. Il tetto dichiarato quindi non protegge: il limite reale è circa (limite fd − 6)/6 connessioni vive. Raggiunto quel punto, osservato localmente: (1) le nuove connessioni falliscono; secondo quanti descrittori restano ricevono `502 Bad Gateway` (creazione del socket fallita) oppure `200 Connection Established` seguito da chiusura immediata, perché `try_clone` fallisce in `relay` dopo che il 200 è già stato scritto; (2) quando anche `accept` fallisce con EMFILE, i cicli di accettazione di proxy e controllo ritentano senza pausa e il motore consuma un core intero senza traffico; (3) su Linux `refresh` non riesce a elencare le interfacce e /status restituisce zero linee (questo terzo effetto dipende da getifaddrs che apre un socket: su macOS non è stato osservato e potrebbe non verificarsi). Tutto rientra da solo quando i descrittori si liberano. La prova usa connessioni vive tenute aperte dal client; non dipende da altri difetti.

**Dove:** `core/src/proxy.rs:79`, `core/src/proxy.rs:429`, `core/src/proxy.rs:490`, `core/src/proxy.rs:82`

**Principale a fiducia inferiore:** Client del proxy locale: processo o utente locale che apre connessioni dirette alla porta del proxy; in via presunta anche una pagina web tramite il browser, entro i limiti di connessioni del browser. Lo stesso stato si raggiunge con uso intenso legittimo.

**Condizioni:**
- Limite di descrittori del processo inferiore a circa 6×2048: vero per i limiti predefiniti comuni (1024 nella sandbox). Il limite effettivo del motore avviato dall'app su macOS non è stato osservato: la soglia reale di connessioni è (limite − 6)/6.
- Numero di connessioni contemporaneamente aperte attraverso il proxy pari a circa un sesto del limite di descrittori; per il ciclo a vuoto servono in più alcune connessioni TCP verso la porta del proxy che occupino gli ultimi descrittori.
- L'attaccante deve poter aprire molte connessioni contemporanee attraverso il proxy. Un processo locale può farlo direttamente (i chiamanti locali non sono autenticati per scelta accettata). Per una pagina web la portata è presunta, non dimostrata: i browser limitano le connessioni contemporanee per proxy e per host.

**Riproduzione locale (sandbox, dati fittizi):**
1. Nella sandbox compilare il motore e avviarlo con un limite di descrittori piccolo (64, 128 o 130) per tenere la prova limitata.
2. Aprire connessioni CONNECT verso il server finto tenendole aperte finché una viene chiusa dal proxy; contare connessioni vive e descrittori del motore.
3. Aprire tre connessioni CONNECT nuove e annotare la risposta e se il proxy chiude.
4. Aprire 12 connessioni TCP inattive verso il proxy, misurare la CPU del motore per 2 s e interrogare /status; poi chiudere tutto e verificare il ritorno alla base.

**Risultato osservato:** Con limite 64 restano vive solo 9 connessioni (fd=60), con limite 128 o 130 solo 20 (fd=126), contro un tetto dichiarato di 2048. Le tre connessioni nuove vengono tutte chiuse dal proxy: con limite 64 e 130 dopo `200 Connection Established`, con limite 128 dopo `502 Bad Gateway`. A descrittori saturi (63/64, 127/128, 129/130) il motore consuma 1,96-1,99 s di CPU in 2 s senza traffico (0,00 s prima) e /status restituisce zero linee. Dopo la chiusura dei client torna a fd=5-6, CPU 0 e linea presente.

**Perché questa priorità:** Serve un numero di connessioni contemporanee pari a un sesto del limite di descrittori, tenute aperte per tutta la durata. Dimostrato solo con un client locale diretto; la portata da una pagina web e il limite reale su macOS non sono stati osservati. Interruzione temporanea del proxy condiviso da tutto il traffico del Mac e un core di CPU occupato; nessuna perdita di dati né di riservatezza; rientra da solo quando le connessioni si chiudono.

**Correzione minima:** All'avvio alzare RLIMIT_NOFILE al massimo consentito e calcolare il tetto di connessioni come (limite − margine)/6; ridurre i descrittori per connessione (evitare i cloni `wake_*`, ad esempio condividendo i socket con Arc); duplicare i socket prima di rispondere 200 e rispondere 503/SOCKS_FAIL se fallisce; dopo un errore di accept attendere 50-100 ms in entrambi i cicli (proxy.rs e control.rs). Test di regressione con limite basso: la connessione in eccesso riceve un errore esplicito e la CPU resta a zero.

### C5. Il controllo CI «nessuna telemetria» passa anche con un host estraneo: nome che inizia come uno consentito, commento con #[cfg(test)], host senza schema o file Swift in sottocartella

**Gravità: Bassa** (probabilità bassa, impatto bassa) · fiducia high · impronta `scripts/check-no-telemetry.sh:ALLOWED:unanchored-allowlist-and-partial-scope`

SECURITY.md dichiara che la CI fallisce se nel codice compare un host remoto non previsto. Lo script che fa questo controllo esce con 0 in quattro casi in cui un host estraneo è presente nel codice esaminato o distribuito. Una pull request che aggiunge un contatto verso un server di terzi può quindi superare il controllo obbligatorio e resta affidata alla sola lettura del diff da parte del manutentore. Oggi nel repository non c'è alcun invio di dati: il difetto riguarda la garanzia dichiarata, non un comportamento esistente del prodotto. È stato osservato solo l'esito dello script; nessun contatto di rete è stato dimostrato.

**Dove:** `.github/workflows/audit.yml:40`, `scripts/check-no-telemetry.sh:16`, `scripts/check-no-telemetry.sh:21`

**Principale a fiducia inferiore:** Autore di una pull request che vuole far entrare nel prodotto un contatto verso un proprio server senza far fallire il passo «Nessuna telemetria».

**Condizioni:**
- Chi propone la modifica è un contributore senza permesso di scrittura su main (pull request da fork o da branch).
- Il manutentore deve approvare e unire la pull request: la riga aggiunta resta visibile nel diff. Il controllo automatico è l'unica parte aggirata.
- Che il job audit sia un controllo richiesto dalla protezione del branch non è visibile da sorgente. In un workflow pull_request lo script eseguito è quello della pull request stessa: un contributore potrebbe anche modificarlo, ma quella modifica sarebbe evidente, mentre le quattro varianti non toccano lo script.

**Riproduzione locale (sandbox, dati fittizi):**
1. Copiare core/, app/Sources/Nakama e scripts/ in una cartella di lavoro isolata, una copia per variante.
2. In ogni copia aggiungere una sola delle righe indicate: T1-T4 in core/src/lib.rs prima della riga 8, T5 come nuovo file Swift in una sottocartella.
3. Eseguire scripts/check-no-telemetry.sh in ogni copia, in una sandbox senza rete, e annotare messaggio e codice di uscita.
4. T1 è il controllo positivo e deve far fallire lo script; la copia senza modifiche deve passare.
5. Per T2, T3 e T4 eseguire cargo check --offline --locked in core/ per verificare che la riga compili.

**Risultato osservato:** Copia senza modifiche: uscita 0. T1 (controllo positivo): uscita 1, «Host remoti non previsti nel codice: https://evil.example». T2, T3, T4 e T5: uscita 0, «Nessun host remoto non previsto.». T2, T3 e T4 compilano con cargo check --offline --locked. Non è stato osservato alcun contatto di rete né la compilazione del file Swift.

**Perché questa priorità:** Le varianti sono banali da scrivere, ma servono una pull request malevola e l'approvazione del manutentore, che vede comunque la riga nel diff. Risultato dimostrato: un controllo dichiarato come garanzia passa con un host estraneo presente. Nessun invio di dati è stato dimostrato e oggi il codice non ne contiene.

**Correzione minima:** Ancorare l'allowlist all'intero «schema://host», leggere in modo ricorsivo core/src e app/Sources (più core/build.rs se esiste) e non troncare i file su #[cfg(test)]: gli host fittizi dei test unitari (a, example.com) vanno elencati in modo esplicito. Provata sulle stesse copie, questa versione passa sul repository attuale e fallisce per T1, T2, T3 e T5. T4 (nome host senza schema) resta non rilevato da un controllo testuale, come un URL con userinfo del tipo «https://github.com@evil.example/», da cui l'estrazione ricava solo «https://github.com», come un URL con userinfo del tipo «https://github.com@evil.example/», da cui l'estrazione ricava solo «https://github.com», come un URL con userinfo del tipo «https://github.com@evil.example/», da cui l'estrazione ricava solo «https://github.com», come un URL con userinfo del tipo «https://github.com@evil.example/», da cui l'estrazione ricava solo «https://github.com»: finché è così, SECURITY.md e docs/STATO.md devono descrivere il controllo come aiuto alla revisione e non come garanzia. Aggiungere alla CI un test dello script con questi casi.

## 5. DA VALIDARE (nessuna gravità assegnata: non sono vulnerabilità confermate)

Per ognuna il percorso nel sorgente è verificato, ma manca un fatto che solo il Mac, un browser o GitHub possono mostrare. Ordine di priorità suggerito. Piani di prova completi, sicuri e limitati a macchine e dati propri in `NEEDS-VALIDATION.md`.

| # | Titolo | Traccia nel sorgente | Blocco principale | Prossimo passo |
|---|---|---|---|---|
| V1 | Il PAC di sistema punta a una porta loopback fissa che un altro processo locale può occupare quando il motore non è in ascolto: possibile dirottamento del traffico del Mac | `core/src/lib.rs:65` → `app/Sources/Nakama/EngineController.swift:103` → `app/Sources/Nakama/EngineController.swift:121` → `app/Sources/Nakama/EngineController.swift:148` → `app/Sources/Nakama/SystemProxy.swift:68` | Swift e macOS non sono eseguibili su questo host: non è osservabile che l'app accetti il finto /status senza avvisi e che, attivato il bonding, networksetup imposti il PAC (fatto decisivo per la finestra 1). | Prova locale: vedi `NEEDS-VALIDATION.md` § V1 |
| V2 | Il PAC può restare impostato dopo una chiusura normale dell'app: la revoca dipende da una lettura globale dello stato, non da ciò che l'app ha scritto | `app/Sources/Nakama/NakamaApp.swift:60` → `app/Sources/Nakama/EngineController.swift:148` → `app/Sources/Nakama/SystemProxy.swift:72` → `app/Sources/Nakama/SystemProxy.swift:50` → `app/Sources/Nakama/EngineController.swift:153` → `app/Sources/Nakama/EngineController.swift:62` | Swift e macOS non sono disponibili su questo host: non è osservabile che cosa restituisce `scutil --proxy` con una VPN di terze parti attiva, senza rete, o subito dopo `networksetup` (casi a e b). | Prova locale: vedi `NEEDS-VALIDATION.md` § V2 |
| V3 | Possibile esecuzione di comandi come root tramite il nome di un servizio di rete: l'apostrofo seguito da un segno combinante potrebbe sfuggire al quoting | `app/Sources/Nakama/SystemProxy.swift:34` → `app/Sources/Nakama/SystemProxy.swift:55` → `app/Sources/Nakama/SystemProxy.swift:60` → `app/Sources/Nakama/SystemProxy.swift:82` | Fatto decisivo non osservabile in questo ambiente (nessun toolchain Swift né macOS; il Foundation di Linux non è comunque quello del bersaglio): se, sulle versioni di macOS supportate dall'app, "x'\u{301}".replacingOccurrences(of: "'", with: "'\\''") lascia invariato l'apostrofo seguito da U+0301. Se lo sostituisce, il candidato è smentito. | Prova locale: vedi `NEEDS-VALIDATION.md` § V3 |
| V4 | Con una VPN attiva, il Bonding può far uscire il traffico dei browser dalla linea fisica, fuori dal tunnel | `app/Sources/Nakama/SystemProxy.swift:78` → `core/src/control.rs:166` → `core/src/interfaces.rs:212` → `core/src/engine.rs:359` → `core/src/sys.rs:403` | Serve macOS con un client VPN a tunnel completo: su questo host non esistono né macOS né Swift, e il ramo macOS di bind_to_interface non viene nemmeno compilato su Linux. | Prova locale + Controllo del titolare: vedi `NEEDS-VALIDATION.md` § V4 |
| V5 | Con il Bonding attivo, una pagina web potrebbe raggiungere i dispositivi della rete privata senza i controlli del browser sulla rete locale | `core/src/control.rs:161` → `core/src/proxy.rs:46` → `core/src/proxy.rs:63` → `core/src/engine.rs:297` → `core/src/proxy.rs:448` | Fatto decisivo esterno al sorgente: non è osservabile qui se Chrome su macOS (versioni con Local Network Access) e Firefox applicano il permesso per la rete locale a una richiesta inoltrata a un proxy HTTP su 127.0.0.1 quando l'URL usa un nome DNS pubblico che risolve a un indirizzo privato. Se lo applicano comunque, o se il comportamento è identico con e senza Bonding, il candidato cade. | Prova locale + Controllo del titolare: vedi `NEEDS-VALIDATION.md` § V5 |
| V6 | Il filtro delle destinazioni non esclude gli indirizzi della macchina stessa | `core/src/proxy.rs:420` → `core/src/proxy.rs:63` → `core/src/engine.rs:359` | Su macOS la connessione in uscita è legata a un'interfaccia con IP_BOUND_IF / IPV6_BOUND_IF: senza un Mac non è osservabile se una connessione legata a en0 verso un indirizzo dello stesso Mac riesce. | Prova locale: vedi `NEEDS-VALIDATION.md` § V6 |
| V7 | watch.yml: la issue da sovrascrivere è scelta per titolo, senza verificare che sia del bot | `.github/workflows/watch.yml:65` → `.github/workflows/watch.yml:66` → `.github/workflows/watch.yml:68` | Il comportamento della ricerca di issue ospitata da GitHub usata da `gh issue list --search` (corrispondenza della frase nel titolo, ordinamento predefinito dei risultati, ritardo di indicizzazione) non è nel sorgente e la sandbox non ha rete: non è osservabile se la issue di un estraneo venga restituita né quale risulti prima quando esiste anche quella del bot. Senza questo fatto resta dimostrabile solo il caso in cui la issue del bot non esiste ancora, e anche quello solo per deduzione. | Prova locale + Controllo del titolare: vedi `NEEDS-VALIDATION.md` § V7 |
| V8 | watch.yml: il percorso dei file trovati in repo esterne entra senza filtri nel corpo della issue di rapporto | `.github/workflows/watch.yml:52` → `.github/workflows/watch.yml:53` → `.github/workflows/watch.yml:54` → `.github/workflows/watch.yml:60` → `.github/workflows/watch.yml:68` | Non osservabile da sorgente né in locale: se la ricerca nel codice di GitHub (API REST search/code) indicizza e restituisce nel campo `path` un file il cui nome contiene a capo o altri caratteri di controllo. Senza a capo l'esterno resta dentro la propria riga d'elenco, che contiene già un suo link per progetto; dentro quella riga può comunque mettere menzioni `@` e testo `www.`, la cui resa dipende dai blocchi 2 e 3. | Prova locale + Controllo del titolare: vedi `NEEDS-VALIDATION.md` § V8 |
| V9 | Plugin di Claude Code abilitato da un marketplace GitHub di terzi senza commit fissato | `.claude/settings.json:6` → `.claude/settings.json:11` | Il comportamento di Claude Code non è nel repository: se chiede conferma prima di aggiungere il marketplace e installare il plugin, quale revisione installa, se e quando la aggiorna da solo. | Controllo del titolare: vedi `NEEDS-VALIDATION.md` § V9 |

Nota su V3: correggere il quoting costa pochissimo (sostituzione letterale sugli scalari Unicode, oppure lista di caratteri ammessi per i nomi dei servizi) e conviene farlo comunque, senza aspettare la prova.

## 6. Note di irrobustimento e schemi positivi

### Priorità consigliate (non sono difetti confermati)

1. **Identità del motore.** Passare al motore un segreto casuale all'avvio e pretenderlo in `/status`; rifiutare l'attivazione del Bonding se il motore avviato dall'app non è vivo; allineare l'interruttore del menu a quello del pannello (oggi il primo si può attivare senza motore).
2. **Stato del proxy di sistema.** Registrare per ogni servizio URL e stato PAC precedenti, ripristinarli alla disattivazione, verificare servizio per servizio con `networksetup -getautoproxyurl` invece di dedurre lo stato da `scutil --proxy`; revocare anche sui servizi disattivati. Oggi chi aveva un proprio PAC lo perde (candidato respinto come vulnerabilità, ma è un difetto funzionale reale).
3. **`--allow-lan`.** Documentarlo in README, `--help` e SECURITY: nessuna autenticazione, vale per ogni rete dell'indirizzo scelto. Avvisare o rifiutare `0.0.0.0`/`[::]`; valutare un elenco di client ammessi (candidato respinto come vulnerabilità: è un'opzione esplicita che l'app non usa mai).
4. **File `.sha256` inutilizzabile.** `scripts/build-app.sh` calcola lo SHA-256 sul percorso assoluto del runner: `shasum -c` fallisce sul Mac dell'utente. Calcolarlo da dentro `dist/`. Spiegare nel README che cosa garantisce (solo download non corrotto) e valutare l'attestazione di provenienza della build.
5. **Trasparenza.** Dichiarare nel README le sonde verso 1.1.1.1, 8.8.8.8 e 9.9.9.9 accanto a «senza server di terzi»; precisare che una linea esclusa continua a ricevere le sonde e, se è la linea predefinita, le richieste DNS.
6. **CI.** Fissare le versioni di `cargo-audit` e `semgrep`; usare un `package-lock.json` per `semantic-release` e i suoi plugin; scegliere la PR da commentare per commit e non per nome del ramo; vincolare la issue di `watch.yml` all'autore `github-actions[bot]`.
7. **Filtro delle destinazioni.** Rifiutare per difesa in profondità IPv4-compatibili, NAT64, 6to4, `0.0.0.0/8`, `240/4` e i nomi con zona (`%`); usare `isInNet(dnsResolve(host), …)` nel PAC.
8. **Limiti di tempo.** Scadenza totale (non per singola lettura) su handshake del proxy e richieste dell'API di controllo; guardia in `Drop` per il contatore dell'API.

### Schemi positivi osservati

- API di controllo: Host esatto + intestazione `X-Nakama` su ogni POST, nessuna mutazione via GET, nessuna intestazione CORS, loopback obbligato anche con `--allow-lan`; 30 forme ostili provate, tutte respinte.
- Risoluzione una sola volta e connessione agli stessi indirizzi filtrati: nessuna finestra di DNS rebinding fra controllo e uso.
- `sys.rs`: descrittore con un solo proprietario (`FdGuard`), letture entro `sa_len`, layout verificati a compilazione e identici all'ABI C su Linux.
- JSON scritto a mano ma con escape completo (verificato su tutti gli scalari U+0000–U+FFFF).
- Workflow: `pull_request_target` senza checkout né `run:`, token in sola lettura dove gira codice delle PR, nome del branch ripulito prima dell'uso, versione validata da espressione regolare prima di ogni azione.
- Nessun segreto nell'albero né nella storia git.

### Elenco completo delle note dei cacciatori

- watch.yml: scegliere la issue di rapporto con un vincolo sull'autore (`--author "github-actions[bot]"` o `author:app/github-actions` nella ricerca) e un'etichetta riservata, oppure fissarne il numero in una variabile della repo.
- watch.yml: spostare SEARCH_TOKEN dall'env del job all'env del solo passo che fa la ricerca; limitare la lunghezza del rapporto (il corpo di una issue ha un tetto di 65536 caratteri: molti risultati o percorsi lunghi fanno fallire l'aggiornamento e fermano il monitoraggio).
- preview.yml riga 82: `gh pr list --head` confronta solo il nome del ramo e include le PR dai fork; selezionare la PR per commit (`gh api repos/$GITHUB_REPOSITORY/commits/$GITHUB_SHA/pulls`) o verificare che `headRepositoryOwner` sia la repo stessa. Riga 88: `--edit-last` modifica l'ultimo commento del bot qualunque esso sia (anche quello del CLA); cercare il proprio commento tramite un marcatore nascosto.
- preview.yml e audit.yml: aggiungere `persist-credentials: false` ad actions/checkout dove non serve il push; passare gli output dei passi alla shell tramite `env:` invece di `${{ }}` nel testo dello script, così la sicurezza non dipende dalla ripulitura a monte.
- cla.yml: spostare i permessi a livello di job e togliere quelli non necessari se l'azione lo consente; limitare il job con un `if:` a livello di job ai soli commenti su PR (`github.event.issue.pull_request`). Verificare una volta, dal sito di GitHub, che lo SHA ca4a40a7… sia davvero il tag v2.6.1 dell'azione e che gli SHA di checkout/upload-artifact/setup-node/gitleaks corrispondano alle versioni indicate: da qui non è verificabile.
- cla.yml: l'allowlist per nome utente si basa sull'autore dei commit, che in git chiunque può dichiarare (comportamento dell'azione non verificato da sorgente): non considerare il controllo CLA verde come prova d'identità; valutare commit firmati obbligatori su main.
- audit.yml: fissare le versioni di cargo-audit e semgrep (`cargo install cargo-audit --version X --locked`, `pip install semgrep==X`, meglio con hash). Il controllo è obbligatorio ma gira dalla versione del workflow e degli script contenuta nella PR: ogni PR che tocca .github/ o scripts/ va riletta a mano. Il controllo «nessuna dipendenza» guarda solo core/Cargo.lock: aggiungere lo stesso per app/Package.swift (assenza di `.package(`) e per un eventuale build.rs.
- release.yml: oltre al rischio accettato sulla major di semantic-release, anche @semantic-release/exec@6, conventional-changelog-conventionalcommits@8 e l'intero albero transitivo sono risolti a ogni rilascio senza lockfile e girano con contents: write prima della build; un package.json + package-lock.json dedicato con `npm ci` chiuderebbe tutto in una volta. Fissare la toolchain con rust-toolchain.toml.
- Rilascio: lo SHA-256 è pubblicato nella stessa Release del DMG e la firma è ad-hoc, quindi non esiste una verifica indipendente dell'origine. Quando possibile: firma Developer ID + notarizzazione, e attestazione di provenienza della build (actions/attest-build-provenance) verificabile con `gh attestation verify`. Proteggere main e i tag `v*` (regole non visibili da sorgente; docs/STATO.md le indica come da fare).
- preview.yml: workflow_dispatch può essere avviato anche su main o su un tag e produce un'anteprima con nome derivato da quel ref; nessun effetto di sicurezza, ma conviene limitare il job `anteprima` ai branch.
- SystemProxy: sostituire il quoting con una lista di caratteri ammessi per i nomi dei servizi (rifiutare caratteri di controllo e segni combinanti dopo «'», «"», «\»), oppure usare .literal / lavorare sugli scalari Unicode; meglio ancora evitare la shell passando gli argomenti a un helper o a `networksetup` uno per uno.
- PAC: non servire il PAC da una porta loopback che chiunque può occupare. Alternative: verificare prima di attivare il bonding che su :1081 risponda il processo figlio avviato dall'app (per esempio un segreto casuale passato al motore all'avvio e richiesto in /status), rifiutare l'attivazione se il motore avviato dall'app non è vivo, e togliere il PAC anche dopo un'uscita anomala (controllo all'avvio successivo: se il PAC è attivo e il motore non parte, proporre subito la disattivazione).
- EngineController.refresh: confrontare almeno `origin` e la versione con quelle attese e non azzerare engineProblem quando `process` è nil; oggi un finto motore nasconde l'errore «porte occupate».
- NAKAMA_ENGINE (app) e NAKAMA_INCLUDE (motore) sono ganci di sviluppo/test presenti anche nei binari di rilascio: limitarli alle build di debug (#if DEBUG, cfg(debug_assertions)) così l'ambiente non può cambiare eseguibile o linee in produzione.
- NakamaApp.swift:96: `Text("… motore \(engine.status?.version ?? "—")")` usa una chiave localizzata con interpolazione; se SwiftUI interpreta il Markdown nei valori interpolati, un finto motore potrebbe mostrare un link nella finestra Informazioni. Usare Text(verbatim:).
- core/src/main.rs:95-99: `nakama status` stampa l'etichetta della porta hardware senza filtrare i caratteri di controllo; un nome di dispositivo con sequenze di escape potrebbe alterare il terminale. Filtrare i caratteri di controllo nelle etichette in interfaces::classify.
- Models.swift: nessun limite alla dimensione di lines/history ricevuti da /status (sondaggio ogni secondo): un finto motore può appesantire o bloccare l'interfaccia; imporre limiti dopo la decodifica.
- Registrare in modo persistente, per ogni servizio, URL e stato PAC precedenti all'attivazione; alla disattivazione ripristinare esattamente quelli e verificare con `networksetup -getautoproxyurl` servizio per servizio, invece di dedurre lo stato da `scutil --proxy`.
- Alla revoca includere anche i servizi disattivati (prefisso `*`) e, all'avvio, cercare l'URL di nakama su tutti i servizi, non solo sul primario.
- Confrontare l'URL PAC per uguaglianza esatta sulla riga intera e legare «Enable» e URL allo stesso dizionario: oggi un URL che inizia con quello di nakama (es. con una query in coda) risulta «di nakama».
- Unire i comandi dei servizi in modo che l'errore di uno sia visibile (raccogliere gli esiti e riportarli) e rileggere sempre lo stato dopo il comando, anche nel ramo d'errore di setBonding.
- Allineare le condizioni dei due interruttori: anche quello del menu dovrebbe rifiutare l'attivazione quando il motore non risponde o quando engineProblem segnala porte occupate; oggi dal menu si può puntare il PAC di sistema a una porta 1081 tenuta da un altro processo (rafforza il candidato già noto sulla porta fissa, non riproposto qui).
- La richiesta di amministratore è generica e compare anche alla chiusura: se l'utente la annulla il PAC resta (già coperto dal candidato noto). Un helper con privilegi e operazioni fisse (già in roadmap) permetterebbe una revoca senza richiesta e limitata a «togli il PAC di nakama».
- Con il motore fermo e nessuno su :1081 il PAC non è scaricabile: il ripiego «; DIRECT» scritto nel PAC non entra in gioco, è macOS a decidere (di norma diretto, a volte con attese). Verificarlo su Mac e correggere la frase del README se serve.
- core/src/json.rs num(): per |x| oltre circa 1,8e306 il prodotto x*100 va in overflow e l'uscita è 'inf'/'-inf', JSON non valido. Oggi non raggiungibile; conviene limitare il valore (clamp) o controllare is_finite() dopo l'arrotondamento.
- core/src/control.rs handle(): viene usata la prima intestazione Host e le copie successive sono ignorate. Nessun browser può inviarne due, ma rifiutare le richieste con più Host (e più X-Nakama) toglie ogni ambiguità.
- core/src/control.rs: aggiungere un controllo esplicito su Origin/Sec-Fetch-Site per i POST (rifiuto se presente e non locale) darebbe una seconda difesa indipendente dal comportamento del preflight CORS dei browser.
- core/src/control.rs serve(): 32 connessioni con timeout di 5 s per singola lettura; un processo locale che invia l'intestazione un byte alla volta può occupare tutti i posti e accecare l'app (che interroga /status). Rientra nel rischio locale accettato e nella disponibilità (unità dei colleghi); un tempo massimo complessivo per richiesta lo chiuderebbe.
- core/src/control.rs pac(): con --listen 0.0.0.0 --allow-lan il PAC annuncia 'PROXY 0.0.0.0:<porta>', che è un problema di funzionamento, non di sicurezza; con una porta di controllo 80 il confronto Host fallisce chiuso perché i browser omettono la porta predefinita.
- Variante da aggiungere alla validazione del candidato già noto core/src/proxy.rs:allowed_destination:own-interface-address-not-filtered (stessa causa, non riproposta): via SOCKS5 con nome di dominio il client può indicare una zona, es. «fe80::1%lo0», indirizzo link-local dell'interfaccia di loopback del Mac, che il filtro accetta. Controllo esatto sul Mac, con una linea che abbia IPv6 globale: avviare «nc -6 -l 18091», poi «curl --socks5-hostname 127.0.0.1:1080 'http://[fe80::1%25lo0]:18091/'» (oppure inviare a mano la richiesta SOCKS5 con ATYP 3 e nome fe80::1%lo0) e vedere se nc riceve la connessione nonostante IPV6_BOUND_IF sulla linea. Una correzione che confronti la destinazione solo con gli indirizzi delle linee non coprirebbe questo caso né gli indirizzi delle interfacce escluse (utun, bridge).
- Nota per lo stesso candidato noto: dal browser i letterali IPv6 non passano dal proxy, perché isPlainHostName è vero per ogni host senza punti (core/src/control.rs:161); gli indirizzi IPv6 propri del Mac sono raggiungibili da una pagina web solo tramite un nome DNS.
- Rifiutare in Target::resolve i nomi che contengono «%» e, in allowed_destination, per difesa in profondità: 0.0.0.0/8, 240.0.0.0/4, IPv4-compatibili (::/96), NAT64 64:ff9b::/96 e 6to4 2002::/16 con IPv4 incorporato non ammesso, fe80::/10 con zona scelta dal client. Oggi nessuna di queste forme raggiunge il loopback (su Linux osservato; su Darwin dedotto), ma il filtro si regge sul comportamento dello stack.
- Controllo facoltativo sul Mac per chiudere il residuo Darwin delle forme IPv6: con «nc -l 127.0.0.1 18092» e «nc -6 -l ::1 18093» attivi, provare attraverso il proxy CONNECT [::127.0.0.1]:18093, [64:ff9b::7f00:1]:18093 e 0.0.0.1:18092; l'esito atteso è 502/504 e nessuna connessione su nc.
- PAC: usare isInNet(dnsResolve(host), …) per mandare in DIRECT anche 172.16.0.0/12, 100.64.0.0/10 e i nomi che risolvono a indirizzi privati; così il browser resta il punto che decide sulle richieste verso la rete locale. Il confronto testuale «10.*» manda in DIRECT anche nomi pubblici come 10.example.com (solo perdita di bonding).
- Con --listen 0.0.0.0 il PAC e /status pubblicano «PROXY 0.0.0.0:porta» (lib.rs:67): pubblicare 127.0.0.1 con la porta del listener.
- Documentare --allow-lan in README e --help: nessuna autenticazione, vale per tutte le reti raggiunte dall'indirizzo di ascolto, consigliare un indirizzo specifico al posto di 0.0.0.0.
- core/src/proxy.rs e core/src/control.rs: aggiungere una scadenza totale per handshake/intestazione (oggi il timeout vale per singola lettura: 32 connessioni lente bloccano l'API di controllo per ore, 2048 il proxy; raggiungibile solo da processi locali).
- core/src/control.rs: rilasciare CONTROL_OPEN con una guardia in Drop come OpenGuard, così un futuro panico in `handle` non consuma slot per sempre.
- core/src/engine.rs `probe_all`: usare `thread::Builder::spawn` e gestire l'errore; oggi un fallimento nella creazione del thread fa terminare per sempre il thread delle sonde.
- core/src/engine.rs `remember`: quando la mappa sticky è piena eliminare le voci più vecchie invece di svuotarla; oggi 4096 host nuovi (anche generati da una pagina web con sottodomini) cancellano l'affinità di tutti i siti.
- core/src/engine.rs `weight`: `peak_down` cresce anche con il traffico verso bersagli nella LAN della linea e decade lentamente (2%/s), gonfiando il peso Internet di quella linea; escludere il traffico locale dalla stima.
- core/src/proxy.rs `pump`: 64 KiB di buffer per direzione e due thread per connessione; al tetto di 2048 sono circa 256 MiB e 4096 thread. Valutare buffer più piccoli e un tetto coerente con i limiti di thread del sistema.
- core/src/proxy.rs `handle_http`: `upstream.write_all(&new_head)` e il relay non hanno timeout di scrittura sull'upstream.
- core/src/interfaces.rs Iface::contains + core/src/engine.rs Engine::candidates: applicare la scorciatoia «rete locale» solo se la maschera è contigua e non più larga di /8 (o /16) e la destinazione è privata (10/8, 172.16/12, 192.168/16, 169.254/16, 100.64/10); per tutte le altre destinazioni usare la scelta normale con salute, pesi e failover. Test di regressione: linea 10.0.0.5 con maschera 128.0.0.0 e destinazione 93.184.216.34 deve restituire entrambe le linee; linea 142.250.0.9/15 e destinazione 142.251.209.14 idem. Oggi il motore replica soltanto ciò che il sistema operativo fa già con la stessa maschera, ma il limite toglie alla rete la possibilità di scavalcare la modalità sicura e il failover di nakama.
- core/src/engine.rs probe_all: la stretta di mano TCP da sola non distingue una linea funzionante da un portale di accesso o da una rete che risponde al posto di chiunque. Verificare almeno un byte atteso (per esempio che il server risponda a un ClientHello con un record TLS) oppure declassare la linea quando le connessioni reali si chiudono subito dopo l'apertura senza dati ricevuti.
- core/src/engine.rs probe_all: saltare le linee disattivate dall'utente (filtrare con usable() anziché solo present), così su una rete esclusa non esce più alcun pacchetto generato da nakama.
- core/src/proxy.rs relay / core/src/control.rs disable: alla disattivazione di una linea chiudere anche le connessioni già aperte su di essa, oppure dichiarare nell'interfaccia che la disattivazione vale solo per le nuove connessioni.
- core/src/engine.rs Line::new: la scelta di disattivare una linea non è salvata; al riavvio del motore ogni linea torna attiva. Salvare la scelta (per nome di interfaccia o di rete) oppure far partire disattivate le reti mai viste.
- README.md, «Limiti noti»: rendere esplicito il caso che oggi si deduce soltanto: anche quando una linea è esclusa dal pannello, se è la linea predefinita di macOS continua a ricevere le richieste DNS (quindi il suo gestore vede i nomi dei siti e sceglie gli indirizzi a cui nakama si collega sulle altre linee) e il traffico delle app che ignorano il proxy.
- DashboardView.swift:276: l'aiuto «Includi o escludi questa linea» può precisare «per le nuove connessioni del Bonding», così non viene letto come isolamento dalla rete.
- engine.rs:407-410 `probe_all` filtra solo per `present`: le sonde TCP verso 1.1.1.1/8.8.8.8/9.9.9.9 continuano ogni 2 s anche sulle linee escluse. Nessun dato dell'utente, ma chi esclude una linea a consumo o non fidata non se lo aspetta; valutare di sospenderle o diradarle sulle linee escluse.
- engine.rs:290-299: la scorciatoia di sottorete guarda solo le linee utilizzabili; una destinazione nella sottorete privata di una linea esclusa viene quindi tentata sulle altre linee, cioè inviata al gateway di un'altra rete. Meglio rifiutare la connessione quando la destinazione appartiene alla sottorete di una linea presente ma esclusa.
- Per chiudere il backlog «DNS sulla linea scelta» (docs/STATO.md:83): risolvere con il resolver della linea scelta (su macOS richieste vincolate all'interfaccia) e, finché non c'è, non considerare «stesso sito» due risposte DNS ottenute da reti diverse.
- proxy.rs:46: `to_socket_addrs` non ha timeout e non ha cache; già annotato da h2-avail, qui solo richiamato.
- allowed_destination: rifiutare anche gli indirizzi IPv4-compatibili (::a.b.c.d) e NAT64 (64:ff9b::/96) applicando il filtro IPv4 all'indirizzo incorporato, e gli indirizzi IPv6 con scope (fe80::/10 con zona). Su Linux non raggiungono il loopback (connessione fallita), ma il filtro oggi li accetta.
- parse_request: rifiutare i nomi d'intestazione che contengono tabulazioni o altri caratteri fuori dal `token` HTTP (oggi è escluso solo lo spazio), così una riga che inizia con tabulazione non viene inoltrata come ripiegamento dell'intestazione precedente.
- rewrite_plain: eliminare anche le intestazioni elencate nel valore di `Connection` e `TE`/`Upgrade` non richiesti, come previsto per le intestazioni hop-by-hop.
- socks5_handshake: verificare che il byte riservato (RSV) sia zero e limitare i nomi di dominio a caratteri validi per un nome host prima di passarli al risolutore.
- core/src/sys.rs, bind_to_interface (Linux): rifiutare un nome d'interfaccia vuoto o più lungo di 15 byte prima di SO_BINDTODEVICE; con nome vuoto il kernel rimuove il vincolo e la connessione esce senza legame (osservato localmente). Oggi il nome arriva solo da getifaddrs, quindi non è sfruttabile.
- core/src/sys.rs, read_sockaddr/read_netmask_v4 (macOS): controllare sa_len >= 2 prima di leggere sa_family, così anche la famiglia è letta entro la lunghezza dichiarata e non ci si appoggia all'arrotondamento interno di getifaddrs.
- core/src/sys.rs: sockaddr_len e read_addr_bytes sono funzioni sicure che dereferenziano un puntatore grezzo; dichiararle `unsafe fn` (sono private) rende esplicito il contratto per i futuri chiamanti.
- core/src/sys.rs: sockaddr_in ha allineamento 2 invece di 4 perché sin_addr è [u8; 4]; senza effetto con il kernel, ma un'asserzione a compilazione su align_of (o un campo u32) allineerebbe la dichiarazione al C. Aggiungere asserzioni di dimensione anche per ifaddrs e pollfd.
- core/src/sys.rs, nfds_t = u64 e O_NONBLOCK/SOL_SOCKET/SO_ERROR per Linux valgono solo su x86_64/aarch64 (e simili a 64 bit): aggiungere un compile_error! per target_pointer_width diverso da 64 o architetture con costanti diverse (mips, sparc, alpha), invece di compilare in silenzio con ABI sbagliata.
- core/src/sys.rs, platform_setup (macOS): FD_CLOEXEC è impostato dopo socket(); se un altro thread avvia `networksetup` in quella finestra, il processo figlio eredita il socket. Stessa finestra della libreria standard di Rust su macOS; effetto limitato a un figlio fidato di breve durata.
- core/src/sys.rs, connect_via: dopo EINTR poll riparte con il timeout intero; calcolare il tempo residuo da un Instant per rispettare il limite anche in presenza di segnali ripetuti.
- core/src/sys.rs, bind_to_interface (macOS): l'indice d'interfaccia è quello memorizzato al rilevamento; se l'interfaccia sparisce e l'indice viene riassegnato, la connessione si lega alla nuova interfaccia. Risolvere di nuovo il nome (if_nametoindex) al momento del collegamento o confrontare i due valori.
- Limite di copertura: i rami macOS (sa_len, maschera con famiglia 0, IP_BOUND_IF, SO_NOSIGPIPE, costanti Darwin) sono stati verificati solo da sorgente; miri non è installato su questo host e non supporta comunque getifaddrs. Una prova su Mac con AddressSanitizer (cargo +nightly test -Zsanitizer=address) chiuderebbe il residuo.
- --allow-lan: il proxy accetta qualsiasi indirizzo sorgente. Con --listen 0.0.0.0 o [::] resta aperto e senza autenticazione su ogni rete a cui il Mac si collega (Wi-Fi pubblico, IPv6 globale), non solo sulla «rete di casa». Accettare solo client nelle sottoreti private delle linee, o richiedere un indirizzo di ascolto esplicito.
- --allow-lan con --listen 0.0.0.0: il PAC e /status pubblicano «PROXY 0.0.0.0:<porta>» (osservato in locale). Usare un indirizzo raggiungibile o rifiutare l'indirizzo non specificato.
- --control 127.0.0.2:<porta> è accettato ma host_allowed riconosce solo 127.0.0.1, localhost e [::1]: l'API risponde 403 al proprio indirizzo. Accettare solo 127.0.0.1 e ::1 oppure derivare gli Host ammessi dall'indirizzo di ascolto.
- Le sonde di latenza contattano ogni 2 secondi 1.1.1.1, 8.8.8.8 e 9.9.9.9 (più due IPv6) su ogni linea. Dichiararlo nel README accanto a «senza server di terzi» e aggiungere gli indirizzi all'elenco esplicito del controllo di telemetria.
- audit.yml gira solo su pull_request verso main; release.yml non riesegue gitleaks, Semgrep né il controllo di telemetria. Rendere obbligatoria la protezione di main o ripetere i controlli prima del rilascio.
- .gitignore: aggiungere *.pem, *.key, *.p8, *.cer e *.keychain prima di introdurre i certificati Apple e le chiavi di notarizzazione previste.
- .gitleaks.toml e Semgrep (--exclude .claude) escludono per percorso le skill copiate, che contengono script eseguiti nelle sessioni di sviluppo: restringere l'allowlist ai file di documentazione o verificare l'identità dei file con il commit in SOURCES.md.
- NAKAMA_INCLUDE è letta anche dal motore di produzione e forza l'uso di interfacce escluse (loopback, VPN). Limitarla alle build di test (cfg(test) o feature).
- Fissare la toolchain Rust (rust-toolchain.toml) per i binari di rilascio.
- check-markers.sh non controlla Package.swift, Cargo.toml e i workflow, ed è solo un controllo di provenienza: non presentarlo come difesa.
- Il file .sha256 non è usabile così com'è: scripts/build-app.sh riga 89 esegue shasum sul percorso assoluto "$DIST/Nakama-$VERSION.dmg", quindi il file pubblicato contiene il percorso del runner (es. /Users/runner/work/…/dist/Nakama-X.Y.Z.dmg) e `shasum -a 256 -c` sul Mac dell'utente fallisce per file non trovato. Calcolarlo con `(cd "$DIST" && shasum -a 256 "Nakama-$VERSION.dmg" > "Nakama-$VERSION.dmg.sha256")`.
- Scrivere nel README, accanto al passo «Apri comunque», che cosa garantisce oggi il rilascio: la firma ad-hoc non identifica l'autore e lo SHA-256 pubblicato nella stessa Release serve solo a rilevare un download corrotto; l'unica fonte da cui scaricare è la pagina Releases del repository. Oggi nessun documento spiega a cosa serve lo SHA-256, quindi un lettore può attribuirgli più valore di quello che ha.
- Aggiungere una radice di fiducia indipendente dal canale, possibile anche senza account Apple: attestazione di provenienza della build (actions/attest-build-provenance in release.yml, verificabile con `gh attestation verify Nakama-X.Y.Z.dmg --repo FraCaruso/nakama`), che lega il DMG al workflow, al repository e al commit; in alternativa, riportare lo SHA-256 nel corpo delle note di rilascio.
- L'istruzione «Apri comunque» va ripetuta a ogni aggiornamento finché la firma è ad-hoc (l'identità del codice cambia a ogni build): abitua l'utente a superare Gatekeeper, e chiunque redistribuisca una copia modificata può dare le stesse identiche istruzioni. È la conseguenza dichiarata della decisione in docs/STATO.md; si chiude solo con Developer ID e notarizzazione, già in backlog.
- La firma in scripts/build-app.sh righe 77-78 non attiva l'hardened runtime (`--options runtime`) né dichiara entitlements: da aggiungere quando si passa a Developer ID (la notarizzazione lo richiede) e utile già ora contro l'iniezione di librerie nel processo che chiede la password di amministratore.
- La verifica post-rilascio della skill release-mac (righe 50-55) non confronta lo SHA-256 del DMG scaricato con quello allegato né esegue `codesign --verify --strict` sull'app scaricata: aggiungere i due controlli, e precisare che il marker d'origine è una stringa pubblica che non prova l'origine del binario.
- Le anteprime (preview.yml righe 69-77) sono DMG ad-hoc identici per aspetto ai rilasci e si aprono con la stessa procedura «Apri comunque»: indicare nel commento alla PR che sono build di prova di un branch non revisionato.

## 7. Copertura

26 unità nel registro (`coverage-ledger.json`): **14 coperte** senza candidati, **12 con candidati** (16 impronte: 5 confermate, 9 da validare, 2 respinte), 0 bloccate, 0 rinviate, 0 fuori ambito.

| Ondata | Unità | Origine |
|---|---|---|
| 1 | 19 | piano iniziale dalla ricognizione |
| 2 | 5 | 3 segnalate dai cacciatori, 2 dal critico (operatore di rete ostile; filtro sul ramo macOS) |
| 3 | 1 | critico finale, primo passaggio (ciclo di vita del proxy di sistema) |
| 4 | 1 | critico dopo la terza ondata (DNS non legato alla linea) |

Critici: dopo l'ondata 1 → 2 unità; dopo la 2 → nessuna; finale (1º) → 1 unità; dopo la 3 → 1 unità; dopo la 4 → nessuna; **finale (2º) → nessuna**.

Esclusioni motivate: compagni AI/LLM, client-side, cloud e isolamento dei dati non selezionati perché il prodotto non ha quelle superfici. Rischi già accettati dal titolare e non riproposti: chiamanti locali non autenticati su loopback; `semantic-release` fissato alla sola major. Impronte respinte, citate perché spiegano due decisioni di copertura: `core/src/lib.rs:run+core/src/proxy.rs:serve:allow-lan-no-client-or-destination-scoping` e `app/SystemProxy.script:pac-preesistente-sovrascritto-e-mai-ripristinato` (entrambe riportate come irrobustimento ai punti 2 e 3).

File di questa cartella: `REPORT.md`, `FINDINGS-DETAIL.md`, `NEEDS-VALIDATION.md`, `findings.json`, `coverage-ledger.json`, `architecture.md`, `run-metadata.json`, `agents/*/artifacts/` (prove locali citate dal registro).
