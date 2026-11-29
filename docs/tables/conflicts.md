---
layout: default
title: Cross-source conflicts
---

# Cross-source conflicts and decisions

Per PLAN §5.1: every contradiction found while crossing the sources (davd.io retro-spec,
Kipple conformance tests + compatibility.md, FreshRSS greader.php, Miniflux
googlereader, chyroc/greader) is listed here with each source's position and the decision
taken. The checker rule follows the decision; the losing positions become divergences
(`divergences.md`) and produce warnings, not fails.

## Client evidence (2025-11 cross-check, per author request)

Three real GReader clients were analyzed to see what is actually expected on the wire:

- **NewsFlash** — `greader_api` crate 0.8.0 (gitlab.com/news-flash/greader_api) + the app
  (gitlab.com/news-flash/news_flash, `feed_api_impls/freshrss`): POST `accounts/ClientLogin`
  with form `Email`/`Passwd` only; parses response lines with `splitn(2, '=')` and reads only
  the `Auth` key; sends `Authorization: GoogleLogin auth=<token>` on GET **and** POST; POST
  bodies carry `T=<post_token>` (fetched from GET `reader/api/0/token`, used raw) and
  `output=json` in the query; write endpoints must answer body `OK` (`check_ok_response`
  requires `response.trim() == "OK"`); HTTP 401 **and** 403 both map to AccessDenied →
  automatic re-login; `output=json` on every JSON GET; stream queries send `ot`/`nt` in
  **seconds** (`ot` = newer-than lower bound, `nt` = older-than upper bound), `r=o`, `n`,
  `c`, `xt`/`it`; `mark-all-as-read` sends `ts` in **microseconds** (`as_microsecond()`, 16
  digits); never requests `s=.../read` (unread = reading-list + `xt=.../read`); item ids:
  parses long-hex `items[].id`, uses `itemRefs[].id` verbatim, sends `i=` as decimal; ignores
  the top-level stream `id`; uses `n` up to 10000 for ids chunks.
- **Read You** (ReadYouApp/ReadYou, Kotlin `GoogleReaderAPI.kt`): POST `accounts/ClientLogin`
  with `output=json&Email&Passwd&client=ReadYou&accountType=HOSTED_OR_GOOGLE&service=reader`;
  parses JSON `Auth` or, on text fallback, the first line starting with `Auth=`; header
  `GoogleLogin auth=<token>` on GET and POST; auto-adds `T=` to every POST body; `/token`
  body used raw; 401 → re-login, 400 handled distinctly, all other non-2xx generic; always
  `output=json`; uses `s=user/-/state/com.google/read` (or `s=reading-list&it=read`) for
  read items — i.e. expects read-only results, and `xt=read` for unread; forwards `ot`
  verbatim with `c` for pagination, never sends `nt`; `mark-all-as-read` sends optional
  `ts=<Long>`; never calls `tag/list`; parses but never reads the contents top-level `id`;
  accepts both item-id forms; write success = any 2xx (does not require `OK`); `n=1000`
  default on ids calls.
- **EasyRSS** (davidsun/EasyRSS, Java/Android): login `accounts/ClientLogin` with
  `accountType=GOOGLE&service=reader&source=...&Email&Passwd`; parses the line after `Auth=`;
  list queries always append `client=android&output=json&ck=<ms>`; `stream/contents/<uid>`
  with `r=n`, `n=20`, `c`, `nt=<newestItemTime>`, `xt=user/-/state/com.google/read` for
  unread, `likes=false&comments=false`; `edit-tag` POST with `T` param + `i`/`a`/`r`;
  token stored raw; never uses the `s=.../read` stream; uses `unread-count`.

**Trend:** where davd.io's prose and the implementations disagreed, the real clients side
with the implementations (ot = newer-than seconds, not "older than"; read stream read-only;
ts sent as microseconds). The decisions below follow that trend.

## C-01 — ClientLogin endpoint path
- [DAVD] heading says `/accounts/ClientLogin`, its endpoint line says `POST /accounts/ClientLoginRequest`.
- All implementations (FreshRSS, Miniflux, Kipple, chyroc) route `/accounts/ClientLogin`.
- Client evidence: all 3 clients POST to `<base>/accounts/ClientLogin` (NewsFlash test also pins the GET form); params beyond Email/Passwd vary (EasyRSS accountType/service/source, ReadYou output/client/accountType/service, NewsFlash none).
- **Decision:** rule path = `/accounts/ClientLogin` (AUTH-01), Email+Passwd required, extra params optional. RESOLVED.

## C-02 — ClientLogin failure status
- 401: Kipple, Miniflux, FreshRSS (bad password). 403: original Google service (per Kipple D1). 400: chyroc; FreshRSS for unknown username.
- Client evidence: NewsFlash maps 401 AND 403 to AccessDenied → re-login; ReadYou handles 400/401 distinctly; EasyRSS just fails when no `Auth=` line. Clients tolerate 401/403/400 as long as login simply fails.
- **Decision:** 401 is the rule (AUTH-04). 403/400 = DIV-01 warnings. RESOLVED.

## C-03 — LSID value / response parsing
- `null`: DAVD, FreshRSS, Kipple, chyroc. Same token as Auth: Miniflux.
- Client evidence: all 3 clients split lines on the first `=` (or read `Auth=` prefix) and use ONLY the `Auth` value; SID/LSID are never read.
- **Decision:** keys SID/LSID/Auth present (AUTH-03), parse on first `=` (AUTH-02); LSID value not asserted (DIV-02). RESOLVED.

## C-04 — Authorization header case sensitivity
- PLAN requires "header Authorization insensible à la casse". FreshRSS: header name case-insensitive, value via parse_str. Miniflux: scheme `GoogleLogin` and field `auth` case-SENSITIVE. Kipple: only `auth=` prefix compared. chyroc: literal `auth=` split, no scheme check.
- Client evidence: all 3 clients send exactly `Authorization: GoogleLogin auth=<token>` (capital G/L, lowercase `auth=`), on GET and POST.
- **Decision:** canonical form must work on all methods (AUTH-07/08); checker also probes a lowercase header NAME expecting success (DIV-04 warning for Miniflux's case-sensitive scheme). RESOLVED.

## C-05 — POST authentication mechanism
- Header accepted on POST: Kipple, FreshRSS. T-only on POST: Miniflux. Header-only: chyroc.
- Client evidence: NewsFlash and ReadYou send BOTH the header and `T=` in the POST body; EasyRSS sends `T` as a param with the header. All flows work on Miniflux because its ClientLogin Auth token doubles as the edit token.
- **Decision:** header works on all methods AND T=<token> accepted on writes (AUTH-07/13); DIV-06 warnings. RESOLVED.

## C-06 — /token body format
- Exactly 57 chars 'Z'-padded: DAVD, FreshRSS. >=57 'Z'-padded text/html: chyroc. Raw token: Kipple, Miniflux.
- Client evidence: all 3 clients use the token raw (NewsFlash stores it as post_token, ReadYou/EasyRSS as a string); none checks length or padding. T is trimmed before compare server-side (AUTH-12).
- **Decision:** non-empty text/plain token (AUTH-14); 57-char padding = DIV-03 warning. RESOLVED.

## C-07 — 401 body text and bad-token header
- `Unauthorized!` + `Google-Bad-Token: true` (FreshRSS); both bad-token headers + `Unauthorized!` (Kipple); `Unauthorized` + `X-Reader-Google-Bad-Token: true` (Miniflux); chyroc has no 401.
- Client evidence: no client reads the 401 body or checks a bad-token header; they only use the status (401/403) to trigger re-login.
- **Decision:** 401 status is the rule (AUTH-09); at least one bad-token header present (AUTH-10); exact body = DIV-05 warning. RESOLVED.

## C-08 — output param required vs default
- output=json mandatory (else 501/400): FreshRSS (501), Miniflux (400). Default json / absent OK: DAVD, Kipple, chyroc.
- Client evidence: all 3 clients always send `output=json` on JSON endpoints (EasyRSS appends it to every list query).
- **Decision:** with explicit `output=json` every server returns JSON (FMT-01); absent-output JSON default per DAVD (SUBS-03) with FreshRSS/Miniflux as DIV-07 warnings. RESOLVED.

## C-09 — read stream semantics — RESOLVED (author decision + client evidence)
- [DAVD §1.3]: `user/-/state/com.google/read` should return ALL items because most clients rely on it.
- Kipple, FreshRSS, Miniflux: `read` returns read-only items.
- Client evidence: NewsFlash and EasyRSS never request the read stream (unread = reading-list + `xt=read`); ReadYou requests `s=.../read` expecting read-only itemRefs (or uses `reading-list&it=read`). No client relies on read=all.
- **Author decision:** read-only, consistent with reference implementations; warn if all items are returned, with a message noting most GReader reimplementations return read-only entries.
- **Decision:** rule STREAM-15 = `s=user/-/state/com.google/read` returns only read items; servers returning all get a DIV-22 warning. RESOLVED.

## C-10 — ot/nt direction — RESOLVED (client evidence)
- [DAVD]: ot = "older than" (seconds). FreshRSS/Miniflux/Kipple: ot = lower bound in seconds (items >= ot), nt = upper bound. chyroc ignores ot.
- Client evidence: NewsFlash's `greader_api` sends `ot` = newer-than and `nt` = older-than, both `as_second()` — i.e. ot is a LOWER bound in seconds, matching the implementations, not davd's wording. EasyRSS sends `nt` only. ReadYou forwards `ot` verbatim for pagination.
- **Decision:** units = seconds AND direction = ot newer-than (lower bound), nt older-than (upper bound) — rule STREAM-04 asserts seconds units and the lower/upper-bound semantics; davd's "older than" wording is the outlier (DIV-10). RESOLVED.

## C-11 — mark-all-as-read ts units — RESOLVED (client evidence)
- [DAVD]: ts = UNIX seconds. Kipple: digit-count heuristic (16 digits = µs). Miniflux: >=16 digits = µs else seconds. FreshRSS: nanoseconds.
- Client evidence: NewsFlash sends `ts` as `as_microsecond()` (16 digits); ReadYou sends an opaque Long. So 16-digit microseconds is the client-realistic value and is accepted by Kipple and Miniflux heuristics.
- **Decision:** rule EDIT-09 = a 16-digit microsecond `ts` must be accepted and bound the marking; seconds (DAVD) and ns (FreshRSS) are DIV-16 warnings. RESOLVED.

## C-12 — tag/list system tags
- DAVD: minimum 4 system tags. Kipple: starred + reading-list + folders. FreshRSS: starred + reading-list + org.freshrss/*. Miniflux: starred only, user/<uid>/ prefix. chyroc: starred + labels + synthesized `default`.
- Client evidence: ReadYou never calls tag/list; NewsFlash reads only `user/-/label/*` entries and ignores `type`/`unread_count`.
- **Decision:** starred must be present (SUBS-09); DAVD 4-tag set kept as SUBS-10 with deviations as DIV-08 warnings. RESOLVED.

## C-13 — stream/contents top-level id
- DAVD/Kipple: echoes requested stream. FreshRSS/Miniflux: always reading-list.
- Client evidence: NewsFlash ignores the field (`id: _`); ReadYou parses but never reads it.
- **Decision:** id must be present and a string (STREAM-09); echo behavior = DIV-12 warning. RESOLVED.

## C-14 — item ID output padding in contents
- Zero-padded 16-hex long form: DAVD, Miniflux, Kipple. Unpadded hex: chyroc. Decimal strings in itemRefs: all agree.
- Client evidence: NewsFlash converts long-hex → decimal and sends decimal `i=`; ReadYou handles both forms; EasyRSS sends raw uids.
- **Decision:** padded long form in contents (ITEMS-03), decimal in ids (ITEMS-04/STREAM-01); all input forms accepted (ITEMS-02); chyroc = DIV-13/14 warnings. RESOLVED.

## C-15 — unknown endpoint behavior
- 200 `[]`: Kipple, Miniflux. 400: FreshRSS. Empty 200: chyroc.
- Client evidence: clients only call known endpoints; none relies on the fallback.
- **Decision:** no 5xx, 200-family answer (FMT-04); exact body = DIV-21 warning. RESOLVED.

## C-16 — write success body
- `OK` text/plain: DAVD (Reeder requires the content type), FreshRSS, Kipple, Miniflux. Empty 200: chyroc.
- Client evidence: NewsFlash's crate REQUIRES `OK` on tag_edit/tag_delete/tag_rename/mark_all_as_read/subscription writes (`check_ok_response`); ReadYou accepts any 2xx; EasyRSS checks success only.
- **Decision:** literal `OK` is the rule (EDIT-01, SUBS-05..08, SUBS-13/14); chyroc = DIV-15 warning. RESOLVED.

## C-17 — n on stream/items/ids
- DAVD: up to 10000. Miniflux: optional, capped 10000. Kipple: default 20, cap 100000. chyroc: mandatory, uncapped.
- Client evidence: NewsFlash chunks ids with n=10000 and reads with n up to 100; ReadYou uses n=1000; EasyRSS n=20.
- **Decision:** n accepted up to 10000, optional (STREAM-02); mandatory-n (chyroc) and caps are DIV-09 warnings. RESOLVED.

## C-18 — error status taxonomy
- Kipple: 401/405/413/400/404/503, never 403/429/redirect. FreshRSS: 400/401/500/501/503 text bodies. Miniflux: 400/401/404/500. chyroc: everything 400.
- Client evidence: clients distinguish only 400 and 401 (plus NewsFlash treating 403 like 401); everything else is a generic error.
- **Decision:** base rules assert only 401 for auth (AUTH-09) and 405 for write-on-GET (LIMITS-01); the rest are DIV-17/18/21 warnings. RESOLVED.

## Acceptance criterion (PLAN §5.1)
Zero silently-merged contradictory rules: every endpoint's {rules + divergences} set describes
one coherent behavior for a maximal-compatibility client. All 18 conflicts are now RESOLVED
(C-09/C-10/C-11 via the author decision cross-checked against NewsFlash, Read You and
EasyRSS client code); no open items remain.
