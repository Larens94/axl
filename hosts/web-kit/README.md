# Host web con componenti pronti

Disegna qualsiasi app AXL con [Mantine](https://mantine.dev). Non contiene regole
dell'app: legge `axl-ui/1` (quali pagine esistono) e `axl-ui-data/1` (che cosa
mostrare). Grafici, kanban e gallerie sono mostrati come tabelle.

```sh
npm install
APP=examples/apps/negozio.axl npm run dev     # AXL_URL=http://127.0.0.1:8080
APP=examples/apps/negozio.axl npm run build   # controllo dei tipi e bundle
npm run test:e2e                              # vedi scripts/demo-negozio.sh test
```

Il server di sviluppo tiene browser e AXL sullo stesso indirizzo, così il cookie
resta `HttpOnly`. In produzione serve la stessa regola nel proxy: `/_axl/*` va ad
AXL senza prefisso, le pagine a `index.html`, il resto ad AXL.
