---
layout: default
title: Known divergences
---

# Known divergences between GReader-compatible servers

A divergence is an observable behavior that differs between servers. For each one, the
checker rule is the majority / client-expected behavior (see `rules.csv`); a server that
deviates produces a **warning**, not a fail: "not an error, but a client aiming for 100%
compatibility with this server must handle this behavior".

Sources: [DAVD] = davd.io retro-spec 2025, [RS] = FreshRSS/Miniflux reference servers,
[K] = Kipple (docs/compatibility.md + conformance tests), [CHY] = chyroc/greader.

| id | topic | behaviors per server | client expectation |
|----|-------|----------------------|--------------------|
| DIV-01 | ClientLogin failure status | 401 [K][RS-FreshRSS-bad-pass][Miniflux]; 403 original Google [K D1]; 400 [CHY], 400 unknown user FreshRSS | 401 (rule AUTH-04); others are warnings |
| DIV-02 | LSID value in ClientLogin response | literal `null` [DAVD][FreshRSS][K][CHY]; same token as Auth [Miniflux] | key present (rule AUTH-03); value not asserted |
| DIV-03 | /token body | exactly 57 chars 'Z'-padded [DAVD][FreshRSS], >=57 'Z'-padded text/html [CHY]; raw token [K][Miniflux] | non-empty text token (rule AUTH-14); padding is warning |
| DIV-04 | Authorization header case sensitivity | header name case-insensitive [FreshRSS]; scheme `GoogleLogin` and field `auth` case-SENSITIVE [Miniflux]; scheme word not compared [K]; no scheme check, split on literal `auth=` [CHY] | canonical `GoogleLogin auth=<token>` must work (rules AUTH-07/08) |
| DIV-05 | 401 body and bad-token header | body `Unauthorized!` + `Google-Bad-Token: true` [FreshRSS], both bad-token headers + `Unauthorized!` [K]; body `Unauthorized` (no `!`) + `X-Reader-Google-Bad-Token: true` [Miniflux]; all errors 400 with err text [CHY] | 401 status (rule AUTH-09); header presence rule AUTH-10; exact body is warning |
| DIV-06 | POST authentication | header accepted on POST [K][FreshRSS]; T-only, header ignored on POST [Miniflux]; header-only, T never read [CHY] | header works on all methods; T accepted on writes (rules AUTH-07/13) |
| DIV-07 | output param absent on list endpoints | JSON by default [DAVD][K][CHY]; 501 Not Implemented [FreshRSS]; 400 [Miniflux] | JSON default (rule SUBS-03); strict servers get a warning |
| DIV-08 | tag/list system tags | 4 tags starred/read/reading-list/kept-unread [DAVD]; starred+reading-list+folders [K]; starred+reading-list+org.freshrss/main+important [FreshRSS]; starred only with user/<uid>/ prefix [Miniflux]; starred+labels+synthesized `default` [CHY] | starred present (rule SUBS-09); full 4-tag set is rule SUBS-10, deviations are warnings |
| DIV-09 | n on stream/items/ids | optional, capped 10000 [DAVD][Miniflux]; default 20, cap 100000 [K]; mandatory, uncapped [CHY] | n accepted up to 10000 (rule STREAM-02) |
| DIV-10 | ot/nt direction and support | all implementations and all 3 analyzed clients use seconds with ot = newer-than lower bound, nt = older-than upper bound; DAVD words ot as "older than" (outlier); [K] adds 120 s slack on ot; [CHY] ignores ot (30-day window) | rule STREAM-04 = seconds, lower/upper bounds (resolved C-10) |
| DIV-11 | continuation cursor type | numeric offset echoed as JSON string [Miniflux]; decimal last-item id [FreshRSS]; item-id cursor [K]; opaque passthrough [CHY]; c=0 means absent everywhere | string cursor, disjoint pages (rule STREAM-07) |
| DIV-12 | stream/contents top-level id | echoes requested stream [DAVD][K]; always `user/-/state/com.google/reading-list` [FreshRSS][Miniflux] | id is a string (rule STREAM-09); echo behavior is warning |
| DIV-13 | item ID input forms | decimal + bare 16-hex + tag:.../item/<hex> (+0x, whitespace-trimmed) [DAVD][FreshRSS][Miniflux][K]; long-form only, bad values silently dropped [CHY] | all three forms accepted (rule ITEMS-02) |
| DIV-14 | item ID output in contents | zero-padded 16 hex `tag:google.com,2005:reader/item/%016x` [DAVD][Miniflux][K]; unpadded hex [CHY]; itemRefs ids decimal everywhere | padded long form (rule ITEMS-03/04) |
| DIV-15 | write success body | `OK` text/plain [DAVD][FreshRSS][K][Miniflux]; empty 200 body [CHY] | literal `OK` (rule EDIT-01 etc.) |
| DIV-16 | mark-all-as-read ts units | 16-digit µs is the rule (NewsFlash sends `as_microsecond`; [K] and [Miniflux] heuristics accept 16 digits as µs); seconds [DAVD]; NANOSECONDS [FreshRSS]; unusable ts marks whole stream deliberately [K D4] | 16-digit µs accepted (rule EDIT-09, resolved C-11); seconds/ns are warnings |
| DIV-17 | GET on write endpoints | 405 Allow: POST [K]; 400 Bad Request [FreshRSS] | 405 (rule LIMITS-01) |
| DIV-18 | body size caps | 413 over 4 MiB post-auth / 64 KiB pre-auth, >20000 pairs = 400 [K]; 1 MiB silent truncation [FreshRSS] | rejected, never silently acted on (rule LIMITS-02) |
| DIV-19 | CORS headers presence | ACAO:* on all API paths + expose-headers, max-age 86400 [K]; ACAO:* methods GET,POST headers Authorization max-age 600 [FreshRSS]; none [Miniflux][CHY] | ACAO:* present (rule CORS-01); details are warnings |
| DIV-20 | OPTIONS preflight | 204 pre-auth with CORS headers [K][FreshRSS]; not handled [Miniflux][CHY] | 204 pre-auth (rule CORS-02) |
| DIV-21 | unknown /reader/api/0/* endpoint | 200 `[]` [K][Miniflux]; 400 [FreshRSS]; empty 200 [CHY] | 200, no 5xx (rule FMT-04) |
| DIV-22 | read stream semantics | rule = read-only items (author decision C-09, confirmed by clients: NewsFlash/EasyRSS never query the read stream and use `xt=read` instead, ReadYou expects read-only refs); [DAVD §1.3] claimed read returns ALL items — servers doing that get this warning | rule STREAM-15 = read-only; returning all = warning |
| DIV-23 | user prefix in responses | `user/<numeric id>/...` [Miniflux]; `user/-/...` [DAVD][FreshRSS][K][CHY] | clients must accept both in responses; requests use `user/-/` (rule STREAM-12) |
| DIV-24 | edit-tag labels and conflicts | label a/r applied to items [FreshRSS] (remove asymmetric: user/<name>/label not handled); labels ignored, a folder is never an item property [K D10]; a/r read from body only, conflicting combos = 400 [Miniflux] | state tags only for base rules (EDIT-02..07) |
| DIV-25 | mark-all-as-read on unread/kept-unread stream | marks every unread item [K follows one reference server]; no-op on the other reference server [K D2] | reading-list/feed/label scopes only (rule EDIT-10) |
| DIV-26 | quickadd / ac=subscribe side effects | no network call during the request, address stored as typed (bare domain -> https://, feed:// -> https://), duplicate removed at first fetch (~30 s) [K D13]; FreshRSS quickadd failures are 200 + JSON error field | 200 + numResults (rule SUBS-04); appears at next sync (requires_second_refresh) |
| DIV-27 | subscription/list extras | FreshRSS excludes hidden feeds and adds `frss:priority`; Kipple omits firstitemmsec/sortid, categories without type; Miniflux categories have type folder and user/<uid>/ ids; CHY categories without type | base shape (rules SUBS-01/02) |
| DIV-28 | disable-tag semantics | delete folder + move feeds to default [K][FreshRSS]; reassign feeds to first remaining category, error on last [Miniflux]; delete tag AND its subscriptions [CHY] | answers OK (rule SUBS-14) |
| DIV-29 | rename-tag | bare folder name accepted as dest; merging onto an existing folder allowed only if source has no subfolders; refused merge = OK no-op [K] | s+dest labels, OK (rule SUBS-13) |
| DIV-30 | unread-count details | reading-list count includes archived (unsubscribed-with-starred) feeds [K D14]; [CHY] has no unread-count route; [Miniflux] route not present in extracted code | shape per rule SUBS-11; missing endpoint = fail "not implemented" |
| DIV-31 | ETag / caching extras | ETag + 304 only on subscription/list and tag/list, strong tag (weak when gzip); HEAD answered like GET; gzip for bodies >= 1400 bytes [K D3/D18] | ETag rule SUBS-17; rest is warning-level |
| DIV-32 | output=xml/atom | returns JSON anyway [K D12]; 501 on list endpoints [FreshRSS]; accepted-if-absent [CHY] | json only (rules FMT-01, SUBS-03) |
| DIV-33 | full-text feeds hold | new items of full-text feeds held out of listings up to 60 s (default 30 s) after crawl [K D15] | none (server-internal timing) |
| DIV-34 | label rules | ASCII-only case folding (A-Z), unicode names work [K D19]; nested folders via '/', refused labels ignored with OK [K] | label streams work (rule STREAM-12) |
| DIV-35 | feed/ duality | ac=subscribe expects feed/<absolute URL> [Miniflux][FreshRSS]; edit/unsubscribe expect feed/<numeric id>; stream contents accept feed/<id or url> | subscribe by URL, edit/unsubscribe by id (rules SUBS-05/06) |
| DIV-36 | lenient request parsing | ClientLogin via GET accepted (deprecated) [K][FreshRSS]; any non-multipart body parsed as urlencoded [K]; repeated params merged body-then-query [K][Miniflux] | standard urlencoded POST (rules AUTH-01, ITEMS-01) |
| DIV-32 | ot/nt filter basis | ot/nt filter on item published time, unix seconds [DAVD][FreshRSS][Miniflux][CHY-ignored]; Kipple applies ot on content_changed_at (change-time) and nt on item id, so ot may return all recently-ingested items | rule STREAM-04 = seconds on published; change-time/id-based = warning |
| DIV-33 | ClientLogin Email case sensitivity | case-insensitive [K]; case-sensitive [FreshRSS][Miniflux] | rule AUTH-06 = case-insensitive; case-sensitive = warning |
| DIV-34 | T token trimming on POST | T trimmed before compare [GR][K][FreshRSS]; not trimmed [Miniflux] | rule AUTH-12 = trimmed; not trimmed = warning |
| DIV-35 | ClientLogin output=json | JSON {SID,LSID,Auth} [K][Miniflux]; text SID/LSID/Auth regardless [FreshRSS] | rule AUTH-05 = JSON; text fallback = warning (clients handle both) |
