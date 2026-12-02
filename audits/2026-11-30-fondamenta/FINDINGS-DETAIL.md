# Dettaglio dei difetti confermati — nakama `fondamenta` @ 673965e

Solo i record `confirmed` di gravità media o superiore, copiati da `findings.json`. Tutte le prove sono state eseguite in sandbox locale senza rete, con dati fittizi.

## Proxy HTTP in chiaro: le richieste successive sulla stessa connessione finiscono al primo server

Impronta: `core/src/proxy.rs:handle_http:plain-http-raw-relay-connection-reuse` · Gravità: **Media**

Per le richieste http:// il proxy interpreta e riscrive solo la prima intestazione, poi copia i byte nei due sensi senza più leggerli. Chiede `Connection: close` al server ma non lo impone e non tocca la risposta: se il server risponde con keep-alive, la connessione tra client e proxy resta aperta. Un client che la riusa per un'altra origine (cosa normale con un proxy HTTP; osservata con curl 8.5.0) manda la nuova richiesta, con le sue intestazioni e i suoi cookie, al primo server, che la legge e risponde al posto dell'origine vera. Il proxy non risolve nemmeno il nome della seconda origine. Riguarda solo il traffico http:// in chiaro; le connessioni HTTPS (CONNECT) e SOCKS5 non sono coinvolte. Il riuso da parte di Safari, Chrome e delle app macOS non è stato osservato in questa revisione.

### Causa

handle_http tratta una richiesta HTTP in chiaro come un tunnel: dopo la prima intestazione chiama relay(), che non delimita né la richiesta né la risposta e non chiude la connessione al termine del primo scambio. La garanzia di un solo scambio per connessione è affidata al server remoto (`Connection: close`), cioè alla parte non fidata.

### Comportamento atteso

Ogni richiesta in chiaro deve essere instradata verso la propria destinazione, oppure la connessione col client deve chiudersi (o essere dichiarata `Connection: close` nella risposta) dopo il primo scambio, qualunque cosa faccia il server.

### Traccia

1. `core/src/proxy.rs:411` (handle_http) — Il client invia la prima richiesta `GET http://<server-attaccante>/…`; read_head legge solo la prima intestazione e lascia in `rest` gli eventuali byte successivi.
2. `core/src/proxy.rs:389` (rewrite_plain) — La richiesta riscritta chiede `Connection: close` al server, ma niente obbliga il server a rispettarlo e la risposta non viene modificata.
3. `core/src/proxy.rs:450` (handle_http) — Dopo la prima intestazione la connessione passa a relay() senza alcun limite sul numero di scambi.
4. `core/src/proxy.rs:470` (pump) — Ogni byte successivo del client, compresa una nuova richiesta per un'altra origine con i suoi cookie, viene scritto tale e quale al primo server; la risposta di quel server torna al client.

### Evidenze

- `core/src/proxy.rs:446` — Ramo delle richieste in chiaro: apre la connessione verso la destinazione della prima richiesta, scrive l'intestazione riscritta e chiama relay().
- `core/src/proxy.rs:480` — relay() copia nei due sensi finché una parte chiude; non conosce Content-Length, chunked né la fine della risposta.
- `core/src/control.rs:166` — Il PAC restituisce `PROXY <indirizzo del proxy>; DIRECT` per gli host non locali: i browser usano nakama come proxy HTTP per le richieste http://.

### Attaccante e risorsa (fittizi)

Server HTTP remoto raggiunto dal client attraverso il proxy; nessun accesso alla macchina dell'utente né alla sua rete.

### Input

```
Risposta del server di prova: HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 22\r\nConnection: keep-alive\r\n\r\nRISPOSTA-ATTACCANTE-<n>\n
```

```
curl -sv -x http://127.0.0.1:11080 -H 'Cookie: sessione=FITTIZIA-V07' http://10.99.0.1:18080/prima http://vittima.invalid/privato
```

### Istruzioni

1. Nella sandbox senza rete esterna, compilare il motore con `cargo build --offline --locked` e avviarlo con NAKAMA_INCLUDE=lo: `nakama run --listen 127.0.0.1:11080 --control 127.0.0.1:11081`.
2. Avviare un server di prova su 10.99.0.1:18080 che risponde a ogni richiesta con Content-Length e `Connection: keep-alive` e registra ciò che riceve.
3. Con un solo comando curl, attraverso il proxy, chiedere prima http://10.99.0.1:18080/prima e poi http://vittima.invalid/privato (nome che non esiste), con un cookie fittizio.
4. Come controllo, chiedere http://vittima.invalid/privato da sola su una connessione nuova.
5. Confrontare ciò che il server di prova ha ricevuto e ciò che curl ha stampato.

### Risultato osservato

Riprodotto dal verificatore. curl segnala `Re-using existing connection with proxy` e stampa `RISPOSTA-ATTACCANTE-1` e poi `RISPOSTA-ATTACCANTE-2` come risposta a http://vittima.invalid/privato. Il server di prova riceve sulla stessa connessione, non riscritta, `GET http://vittima.invalid/privato HTTP/1.1` con `Host: vittima.invalid` e `Cookie: sessione=FITTIZIA-V07`. La stessa richiesta su una connessione nuova riceve 502 dal proxy: il nome non esiste, quindi la seconda risposta è arrivata solo dal primo server. Nota: curl applica l'intestazione -H a entrambe le richieste; il cookie è un valore fittizio.

### Condizioni e contenimento

- Il client dell'utente fa una richiesta http:// in chiaro verso un server controllato dall'attaccante (pagina visitata, risorsa incorporata in una pagina http, reindirizzamento).
- Il client riusa la connessione al proxy per richieste verso altri host. Osservato con curl 8.5.0; il comportamento di Safari, Chrome e delle app macOS non è stato osservato (nessun macOS disponibile).
- L'origine colpita è raggiunta in chiaro (http://) e non è tra gli host che il PAC manda in DIRECT; le origini HTTPS non sono esposte.

### Correzione e test di regressione

Nel ramo delle richieste in chiaro di handle_http non affidare la chiusura al server. Soluzione minima: leggere l'intestazione della risposta, togliere `Connection`/`Keep-Alive`, inserire `Connection: close`, inoltrare verso il server solo il corpo dichiarato dalla prima richiesta (Content-Length o chunked) e chiudere la connessione col client alla fine del primo scambio o se il client invia altro. In alternativa, analizzare ogni richiesta successiva e instradarla verso la propria destinazione passando di nuovo da Target::resolve e allowed_destination. Test di regressione: due richieste verso host diversi sulla stessa connessione; la seconda non deve mai arrivare al primo server.
