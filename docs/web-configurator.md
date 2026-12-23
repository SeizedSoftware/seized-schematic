# The web configurator

A browser configures a model without the desktop program: each browser session gets its own copy of a base model,
sees the initial form of a project component, changes its inputs and runs its actions, and downloads the files its
commands write. Decisions: [ADR-0187](adr/0187-web-configurator.md),
[ADR-0293](adr/0293-web-configurator-security.md).

## Converting an installation

Any installation becomes the web configurator by its startup file ([startup.md](startup.md)): with a server port
the program serves browsers instead of opening a window.

```
-configuration
/srv/seized/configuration
-vmargs
-Dconfigurator.server_port=7171
-Dconfigurator.base_models=/srv/seized/base-models
-Dconfigurator.session_models=/srv/seized/sessions
-Dconfigurator.web_model=Demo
-Dconfigurator.web_component=Demo.Feeder1
-Dconfigurator.web_form=start
-Dconfigurator.download_alias=https://configurator.example.com
-Dconfigurator.idle_seconds=1800
-Dconfigurator.max_sessions=50
```

* The base-models folder holds the model files served (`<web_model>.sscm`); it must exist. Resources the model uses
  must be reachable from this computer.
* Each browser session gets a folder `<session_models>/<session>/` with its copy of the model and the files its
  commands write (`output/<project>/…`). A session idle longer than `idle_seconds` ends and its folder is removed.
* The program listens on `127.0.0.1` only, for a reverse proxy on the same computer. To be reached directly from
  other computers it needs `-Dconfigurator.bind_address=<address of this computer>`, or `0.0.0.0` for all of them.
* At most `max_sessions` sessions are open at once (50 by default). When all are taken, one whose visitor has not
  sent anything yet gives way; when all are in use, new visitors are asked to come back later.
* The session folder belongs to this one service. At its start it removes the sessions an earlier run left there.
* The call URL is `http://<host>:<port>/<web_app>/main` (`web_app` defaults to `web`); it shows form
  `web_form` of project component `web_component` (its absolute name).
* Download links use `download_alias` as scheme and host, so they point at the public address behind a proxy.

To try it on one computer:

```
seized-schematic-cli admin demo-model /srv/seized/base-models/Demo.sscm
seized-schematic -startup web.ini
```

and open `http://localhost:7171/web/main`.

## What the browser shows

Groups, lines, tabbed panes (each tab as a section), gaps, labels, text, password, check, toggle, combo and radio
inputs, action buttons and links, loops and web links. A changed input is sent at once and the page drawn again;
an action runs its command on the session's model. Other elements (tables, trees, images, pop-ups, instantiation,
embedded pages, progress bars) show a note that the desktop program shows them.

## Security

There is no sign-in: whoever reaches the address gets a session of their own, on a copy of the model. Where visitors
have to be known, let the reverse proxy ask for it. The proxy is also the place to limit requests per address
(`limit_req` in nginx).

* A visitor can change the inputs and run the actions the page shows them, and nothing else. Text they enter is a
  value, never a formula.
* **An action runs on this computer with the rights of the service.** Give the service an account that can write only
  its session folder, and do not build a command's file name or query from what a visitor enters.
* A session's model is on this computer only. The base model is not: whatever a form or a formula shows of it is public.
* Errors of the server are shown without their reason; the reason is in the service's log (its error output).

## Upgrade and HTTPS

The web configurator is the program itself: to upgrade, stop the service, replace the binary, start it again. Run
it as a service like the job server ([job-server.md](job-server.md), systemd unit).

HTTPS is the reverse proxy's. A sample for nginx with a certificate the administrator obtained:

```
server {
    listen 443 ssl;
    server_name configurator.example.com;
    ssl_certificate     /etc/ssl/configurator/fullchain.pem;
    ssl_certificate_key /etc/ssl/configurator/privkey.pem;
    location /web/ {
        proxy_pass http://127.0.0.1:7171;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-Proto https;
    }
}
```

The certificate file must hold the chain (the server certificate and its intermediates). With the alias set to
`https://configurator.example.com`, download links go through the proxy too, and the browser sends the session cookie
over HTTPS only.

## The desktop's browser renderer

In the desktop program, the preference **Form renderer** (`user.configurator.form_renderer`) chooses how form
pages open: `egui` in the window, `html` in the system browser. With `html` the program listens on `127.0.0.1` on
a free port and opens the page there without asking; every address carries a token, so other users of the
computer cannot reach the model. What is changed in the browser is changed in the open model, as in the window.
