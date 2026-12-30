# Host mobile

App Expo per Android e iOS che disegna qualsiasi app AXL con React Native Paper.
Pagine, campi e permessi arrivano dal server: qui non ci sono regole dell'app.

```sh
npm install
APP=examples/apps/negozio.axl EXPO_PUBLIC_AXL_URL=http://127.0.0.1:8080 npm start
APP=examples/apps/negozio.axl npm run check   # tipi e bundle Android/iOS
```

Il login si apre in una WebView, che condivide il cookie con le richieste; si
aspetta le rotte `/login` e `/home`. Alcuni provider (Google) rifiutano le WebView:
per loro servirà il browser di sistema. Per pubblicare negli store si usa EAS.
