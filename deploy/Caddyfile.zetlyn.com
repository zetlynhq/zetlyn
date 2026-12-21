# /etc/caddy/Caddyfile on n1: zetlyn.com is the Zetlyn website, static files from site/ in
# /srv/zetlyn-site. Addresses of the old Watch service go to the front page. Later the portrait
# server (zetlyn portrait-server) gets /p/* and /api/portraits* here.
{
	email {$ZETLYN_ACME_EMAIL}
}

zetlyn.com {
	encode zstd gzip
	root * /srv/zetlyn-site

	# One page, one address.
	@page path_regexp pg ^(.+)\.html$
	redir @page {re.pg.1} permanent
	redir /impressum /legal permanent
	redir /datenschutz /privacy permanent
	redir /favicon.ico /favicon.png permanent

	try_files {path} {path}.html
	file_server

	handle_errors 404 {
		redir * / 302
	}

	header {
		X-Content-Type-Options nosniff
		Referrer-Policy strict-origin-when-cross-origin
		Strict-Transport-Security "max-age=31536000"
		X-Frame-Options DENY
		Content-Security-Policy "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'none'; frame-ancestors 'none'"
		-Server
	}
}

www.zetlyn.com {
	redir https://zetlyn.com{uri} permanent
}
