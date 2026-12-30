# Connettori: usare servizi che esistono già

AXL non rifà pagamenti, login o email. Dichiara **che cosa** serve (`capacity`),
**chi** lo fa (`skill`) e controlla ciò che passa dal confine.

| Serve | Si usa | Modulo |
|---|---|---|
| Pagamenti | Stripe Checkout | `examples/connectors/pagamenti.axl` |
| Login | un provider OpenID Connect con un solo indirizzo (Auth0, Keycloak, Dex) | `examples/connectors/login.axl` |
| Email | SMTP con Nodemailer, oppure Resend | `examples/connectors/email.axl` |
| SMS | Twilio | `examples/connectors/sms.axl` |
| File | S3 e compatibili, con l'SDK AWS | `examples/connectors/file.axl` |
| Interfaccia web | React + Mantine | `hosts/web-kit` |
| Mobile | Expo + React Native Paper | `hosts/mobile` |
| Prove nel browser | Playwright | `hosts/web-kit/e2e` |
| Pubblicazione | Docker | `Dockerfile`, `deploy/compose.yaml` |

`examples/apps/negozio.axl` li usa tutti: login, ordini, pagamento, email, SMS e allegati.

## Provarlo

Servono Docker, Node 22 e Rust.

```sh
./scripts/demo-negozio.sh        # pagine di AXL     http://127.0.0.1:8080/home
./scripts/demo-negozio.sh web    # React + Mantine   http://127.0.0.1:5173/home
./scripts/demo-negozio.sh test   # tutto il percorso nel browser, poi si ferma
```

Utente `demo@example.com` (o `altro@example.com`), password `password`. Le email
arrivano su <http://127.0.0.1:8025>. Per spegnere i servizi:
`docker compose -f deploy/servizi-locali.yaml down`.

In locale girano stripe-mock, Dex, Mailpit, SeaweedFS e un simulatore che
controlla gli SMS con la specifica ufficiale di Twilio. stripe-mock risponde
sempre "non pagato": il passaggio a `pagato` è provato da
`./scripts/verify-connectors.sh`, che non usa Docker.

### Sul telefono

```sh
cd hosts/mobile && npm install
adb reverse tcp:8080 tcp:8080 && adb reverse tcp:5556 tcp:5556   # Android
EXPO_PUBLIC_AXL_URL=http://127.0.0.1:8080 npm start
```

Con il simulatore iOS `adb` non serve. Per un altro programma:
`APP=examples/apps/altro.axl npm start`.

## Passare ai servizi veri

`cp deploy/locale.env deploy/.env`, poi togli le righe `AXL_CONNECT_*` e inserisci
i tuoi valori. `deploy/.env` è ignorato da Git. Inizia con le chiavi **di prova**.

| Servizio | Variabili | Nel pannello del servizio |
|---|---|---|
| Stripe | `STRIPE_SECRET_KEY` (`sk_test_…`) | niente |
| Login | `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET`, `OIDC_*_PATH` | autorizza `APP_URL/login/ritorno` |
| Email | `SMTP_URL`, `EMAIL_MITTENTE` | verifica il dominio del mittente |
| SMS | `TWILIO_ACCOUNT_SID`, `TWILIO_AUTH_TOKEN`, `TWILIO_FROM` | numero abilitato |
| File | `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY`, `S3_SECRET_KEY` | bucket privato |

`APP_URL` è l'indirizzo pubblico dell'app. Per pubblicarla:
`docker compose -f deploy/compose.yaml up -d --build`, dietro un proxy HTTPS che
imposti lui `X-Forwarded-Proto` (i cookie diventano `Secure`).

## Aggiungere un servizio

```axl
capacity Meteo
  op oggi text -> Result<Previsione> idempotent

skill MeteoEsempio provides Meteo
  native http "https://api.esempio.it"
  config chiave: text = secret("METEO_KEY")
  effect net.read
  request oggi get /v1/oggi/{input}
    auth bearer = config.chiave
    receive gradi = body.current.temp
    fail body.error.message
```

Il compilatore rifiuta il connettore se manca una richiesta o un campo, se
l'indirizzo non è HTTPS, se un segreto finirebbe in un URL, se un'operazione
ripetibile può addebitare due volte, se un effetto non è dichiarato
(`AXL-C901`–`C908`, `AXL-E003`; vedi `examples/invalid/connector.axl`).

A runtime entrano solo i campi dichiarati e validati; i redirect non vengono
seguiti; ogni guasto è un normale errore `Result`. Se serve una libreria invece di
un'API, `native process node file.mjs` esegue un programma con il protocollo
`axl-connector/1` (vedi [runtime-abi](runtime-abi.md)).

## Limiti attuali

- Provato con servizi locali, non con account reali.
- Il login vuole un provider con un solo indirizzo: Google direttamente no, ma
  tramite Auth0 o Keycloak sì.
- Il login non è ancora legato al browser che lo ha iniziato e le sessioni non
  scadono: da risolvere prima di aprire l'app al pubblico.
- Niente webhook: il pagamento si conferma quando il cliente torna sull'app.
- Una chiamata esterna lenta fa attendere le altre richieste fino al suo
  `timeout_ms` (10 secondi se non indicato).
- I connettori non possono fare da `auth` o middleware di una rotta.
- Il caricamento dei file è un'API: le interfacce non hanno ancora il pulsante.
