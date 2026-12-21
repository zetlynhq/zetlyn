# Running zetlyn.com

zetlyn.com is static: the files in `site/`, served by Caddy on n1 (`root@zetlyn.com`) from
`/srv/zetlyn-site`.

```sh
rsync -a --delete site/ root@zetlyn.com:/srv/zetlyn-site/
scp deploy/Caddyfile.zetlyn.com root@zetlyn.com:/etc/caddy/Caddyfile.candidate
ssh root@zetlyn.com 'caddy validate --config /etc/caddy/Caddyfile.candidate --adapter caddyfile && cp /etc/caddy/Caddyfile /etc/caddy/Caddyfile.prev && mv /etc/caddy/Caddyfile.candidate /etc/caddy/Caddyfile && systemctl reload caddy'
```

Back: `cp /etc/caddy/Caddyfile.prev /etc/caddy/Caddyfile && systemctl reload caddy`.
