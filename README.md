# crypto-lab

[![CI](https://github.com/foxhackerzdevs/crypto-lab/actions/workflows/ci.yml/badge.svg)](https://github.com/foxhackerzdevs/crypto-lab/actions/workflows/ci.yml)

A self-hosted Rust computational number theory, cryptography, and FactorDB learning platform (FoxMath algorithms, persistent factorizations, collections, topics, historical timelines, comparisons, and guided exploration). Designed to run alongside `lab-api` on EC2 without an external database, queue, or container stack.

## Architecture

```text
Internet
   |
HTTPS :443 (abhrankan.duckdns.org)
   |
Nginx (TLS termination & auth)
   |-- /school/*, /api/* -> 127.0.0.1:8088 (lab-api)
   `-- /crypto-api/*     -> 127.0.0.1:8089 (crypto-lab)
```

The Rust service binds to `127.0.0.1:8089`. Nginx terminates HTTPS, applies HTTP Basic Auth where configured, and proxies the public `/crypto-api/` prefix to the local service.

JSON requests must use `Content-Type: application/json`. All `/v1/math/*` endpoints support both `GET` (query parameters) for instant browser/CLI exploration and `POST` (JSON bodies) for programmatic pipelines.

## API

| Method | Route | Auth | Purpose |
| --- | --- | --- | --- |
| GET | `/health` | No | Service health |
| GET | `/v1/info` | No | Application metadata and endpoint discovery |
| POST | `/v1/hash` | Basic Auth at Nginx | SHA-256 or SHA-512 digest |
| POST | `/v1/hmac` | Basic Auth at Nginx | HMAC generation |
| POST | `/v1/hmac/verify` | Basic Auth at Nginx | Constant-time HMAC verification |
| GET / POST | `/v1/math/legendre` | Configurable (Public or Basic Auth) | Legendre symbol $(a/p)$ via Euler's criterion |
| GET / POST | `/v1/math/jacobi` | Configurable (Public or Basic Auth) | Jacobi symbol $(a/n)$ for positive odd $n$ |
| GET / POST | `/v1/math/solovay` | Configurable (Public or Basic Auth) | Solovay–Strassen probabilistic primality test |
| GET / POST | `/v1/math/sqrtmod` | Configurable (Public or Basic Auth) | Modular square roots via Tonelli-Shanks |
| GET / POST | `/v1/math/factor` | Configurable (Public or Basic Auth) | Prime factorization via Pollard's rho & trial division |
| GET / POST | `/v1/math/totient` | Configurable (Public or Basic Auth) | Euler's totient $\phi(n)$ and Carmichael $\lambda(n)$ |
| GET / POST | `/v1/math/order` | Configurable (Public or Basic Auth) | Multiplicative order $\mathrm{ord}_m(a)$ and primitive root test |
| GET / POST | `/v1/math/dlog` | Configurable (Public or Basic Auth) | Discrete logarithm solver via Baby-step Giant-step ($g^x \equiv h \pmod p$) |
| GET / POST | `/v1/math/mobius` | Configurable (Public or Basic Auth) | Möbius function $\mu(n)$ |
| GET / POST | `/v1/math/sigma` | Configurable (Public or Basic Auth) | Sum of divisors function $\sigma_k(n)$ |
| GET / POST | `/v1/math/tau` | Configurable (Public or Basic Auth) | Divisor count function $\tau(n)$ |
| GET / POST | `/v1/math/arith` | Configurable (Public or Basic Auth) | Unified arithmetic suite ($\mu(n)$, $\sigma_k(n)$, $\tau(n)$) |
| GET / POST | `/v1/math/crt` | Configurable (Public or Basic Auth) | Chinese Remainder Theorem solver (Extended GCD) |
| GET / POST | `/v1/math/cf` | Configurable (Public or Basic Auth) | Continued fraction expansion & convergents |
| GET / POST | `/v1/math/ecadd` | Configurable (Public or Basic Auth) | Elliptic curve point addition over $\mathbb{F}_p$ |
| GET / POST | `/v1/math/ecmul` | Configurable (Public or Basic Auth) | Elliptic curve scalar multiplication $k \cdot P$ |
| GET / POST | `/v1/math/challenge` | Configurable (Public or Basic Auth) | Seeded, reproducible math & crypto challenges |
| GET / POST | `/v1/math/rsa/keygen` | Configurable (Public or Basic Auth) | Textbook RSA keypair generation $(p, q, n, e, d, \phi, \lambda, d_p, d_q, q_{\text{inv}})$ |
| GET / POST | `/v1/math/rsa/encrypt` | Configurable (Public or Basic Auth) | Textbook RSA encryption ($c \equiv m^e \pmod n$) |
| GET / POST | `/v1/math/rsa/decrypt` | Configurable (Public or Basic Auth) | Textbook RSA decryption with optional CRT acceleration |
| GET / POST | `/v1/math/rsa/crack` | Configurable (Public or Basic Auth) | RSA modulus factoring attack via Pollard $\rho$ |
| GET / POST | `/v1/math/dh/keygen` | Configurable (Public or Basic Auth) | Diffie–Hellman keypair generation ($A \equiv g^a \pmod p$) |
| GET / POST | `/v1/math/dh/derive` | Configurable (Public or Basic Auth) | Diffie–Hellman shared secret derivation ($S \equiv B^a \pmod p$) |
| GET / POST | `/v1/math/dh/crack` | Configurable (Public or Basic Auth) | Diffie–Hellman discrete logarithm recovery via BSGS |
| GET / POST | `/v1/math/fermat` | Configurable (Public or Basic Auth) | Fermat's difference of squares factorization (n = x² − y² = (x − y)(x + y)) with Legendre quadratic residue sieve |
| GET (WS) | `/v1/math/chamber/ws` | Configurable (Public or Basic Auth) | WebSocket stream for real-time Fermat factorization visualization ("The Chamber of Primes") |
| GET / POST | `/v1/math/mersenne` | Configurable (Public or Basic Auth) | Mersenne numbers M<sub>p</sub> = 2<sup>p</sup> − 1, Lucas–Lehmer deterministic primality testing, and prime sequence enumeration |
| GET / POST | `/v1/math/perfect` | Configurable (Public or Basic Auth) | Euclid–Euler even perfect numbers 2<sup>p−1</sup>(2<sup>p</sup> − 1) and aliquot divisor verification (σ(n) = 2n) |
| GET / POST | `/v1/math/pm1` | Configurable (Public or Basic Auth) | Pollard's p − 1 integer factorization with two-stage smoothness bounds (B1, B2) |
| GET / POST | `/v1/math/ecm` | Configurable (Public or Basic Auth) | Lenstra's elliptic curve factorization (ECM) with multi-curve exploration & two-stage smoothness bounds |
| GET / POST | `/v1/math/dixon` | Configurable (Public or Basic Auth) | Dixon's random squares integer factorization with factor base and linear algebra over GF(2) |
| GET / POST | `/v1/math/qs` | Configurable (Public or Basic Auth) | Quadratic Sieve (QS) integer factorization over polynomial sieve array and GF(2) linear algebra |
| GET / POST | `/v1/math/squfof` | Configurable (Public or Basic Auth) | Shanks's square forms factorization (SQUFOF) with binary quadratic form infrastructure |
| GET | `/v1/factordb/lookup` | Public | Query FactorDB record, status (`U`/`P`/`PRP`/`C`/`CF`/`FF`), and factor tree |
| GET | `/v1/factordb/status` | Public | Lightweight FactorDB status check |
| GET | `/v1/factordb/history` | Public | Discovery timeline & provenance events for `n` |
| GET | `/v1/factordb/stats` | Public | Aggregate FactorDB counts |
| GET | `/v1/factordb/recent` | Public | Recently updated FactorDB records |
| GET | `/v1/factordb/methods` | Public | Method leaderboard statistics |
| GET | `/v1/factordb/completions` | Public | Recent `FF` completions |
| GET | `/v1/factordb/dashboard` | Public | Global FactorDB analytics & records |
| GET | `/v1/factordb/graph` | Public | Research Graph JSON API (`node`, `from`/`to`, `category`, `level`, `limit`) |
| POST | `/v1/factordb/submit` | Basic Auth at Nginx | Submit known factor(s) of `n` |
| POST | `/v1/factordb/improve` | Basic Auth at Nginx | Run server-side factoring method (`auto`, `ecm`, `pm1`, `qs`, `squfof`) and persist |
| GET | `/factordb` (+ `/learn`, `/timeline`, `/compare`, `/missions`, `/paths`, `/map`, `/graph`, `/graph/path`, `/tracks`, `/explore/which-algorithm`, `/explore/recommend`, `/explore/journey`, `/guides`, `/topics`, `/collections`, `/workspaces`, `/workbench/:slug`, `/highlights`, `/dashboard`) | Public | Zero-JS server-rendered FactorDB explorer & learning platform |

The public equivalents use the `/crypto-api/` prefix, for example `https://abhrankan.duckdns.org/crypto-api/v1/math/sqrtmod?a=10&p=13`.

### Application information

Request:

```bash
curl -sS https://abhrankan.duckdns.org/crypto-api/v1/info
```

Response:

```json
{
  "service": "crypto-lab",
  "api": "v1",
  "version": "0.35.0",
  "endpoints": [
    "GET /health",
    "GET /v1/info",
    "POST /v1/hash",
    "POST /v1/hmac",
    "POST /v1/hmac/verify",
    "GET /v1/math/legendre",
    "POST /v1/math/legendre",
    "GET /v1/math/jacobi",
    "POST /v1/math/jacobi",
    "GET /v1/math/solovay",
    "POST /v1/math/solovay",
    "GET /v1/math/sqrtmod",
    "POST /v1/math/sqrtmod",
    "GET /v1/math/factor",
    "POST /v1/math/factor",
    "GET /v1/math/totient",
    "POST /v1/math/totient",
    "GET /v1/math/order",
    "POST /v1/math/order",
    "GET /v1/math/dlog",
    "POST /v1/math/dlog",
    "GET /v1/math/mobius",
    "POST /v1/math/mobius",
    "GET /v1/math/sigma",
    "POST /v1/math/sigma",
    "GET /v1/math/tau",
    "POST /v1/math/tau",
    "GET /v1/math/arith",
    "POST /v1/math/arith",
    "GET /v1/math/crt",
    "POST /v1/math/crt",
    "GET /v1/math/cf",
    "POST /v1/math/cf",
    "GET /v1/math/ecadd",
    "POST /v1/math/ecadd",
    "GET /v1/math/ecmul",
    "POST /v1/math/ecmul",
    "GET /v1/math/challenge",
    "POST /v1/math/challenge",
    "GET /v1/math/rsa/keygen",
    "POST /v1/math/rsa/keygen",
    "GET /v1/math/rsa/encrypt",
    "POST /v1/math/rsa/encrypt",
    "GET /v1/math/rsa/decrypt",
    "POST /v1/math/rsa/decrypt",
    "GET /v1/math/rsa/crack",
    "POST /v1/math/rsa/crack",
    "GET /v1/math/dh/keygen",
    "POST /v1/math/dh/keygen",
    "GET /v1/math/dh/derive",
    "POST /v1/math/dh/derive",
    "GET /v1/math/dh/crack",
    "POST /v1/math/dh/crack",
    "GET /v1/math/fermat",
    "POST /v1/math/fermat",
    "GET /v1/math/chamber/ws",
    "GET /v1/math/mersenne",
    "POST /v1/math/mersenne",
    "GET /v1/math/perfect",
    "POST /v1/math/perfect",
    "GET /v1/math/pm1",
    "POST /v1/math/pm1",
    "GET /v1/math/pp1",
    "POST /v1/math/pp1",
    "GET /v1/math/ecm",
    "POST /v1/math/ecm",
    "GET /v1/math/dixon",
    "POST /v1/math/dixon",
    "GET /v1/math/qs",
    "POST /v1/math/qs",
    "GET /v1/math/squfof",
    "POST /v1/math/squfof",
    "GET /v1/factordb/lookup",
    "GET /v1/factordb/status",
    "GET /v1/factordb/history",
    "GET /v1/factordb/stats",
    "GET /v1/factordb/recent",
    "GET /v1/factordb/methods",
    "GET /v1/factordb/completions",
    "GET /v1/factordb/dashboard",
    "GET /v1/factordb/graph",
    "GET /factordb",
    "GET /factordb/dashboard",
    "GET /factordb/highlights",
    "GET /factordb/recent",
    "GET /factordb/partially-factored",
    "GET /factordb/completions",
    "GET /factordb/largest",
    "GET /factordb/random",
    "GET /factordb/methods",
    "GET /factordb/collections",
    "GET /factordb/collections/:slug",
    "GET /factordb/workspaces",
    "GET /factordb/workspaces/:slug",
    "GET /factordb/workbench/:slug",
    "GET /factordb/tracks",
    "GET /factordb/tracks/:slug",
    "GET /factordb/topics",
    "GET /factordb/topics/:slug",
    "GET /factordb/learn",
    "GET /factordb/learn/advanced",
    "GET /factordb/timeline",
    "GET /factordb/compare",
    "GET /factordb/explore/which-algorithm",
    "GET /factordb/explore/recommend",
    "GET /factordb/explore/journey",
    "GET /factordb/guides",
    "GET /factordb/guides/:slug",
    "GET /factordb/missions",
    "GET /factordb/paths",
    "GET /factordb/map",
    "GET /factordb/graph",
    "GET /factordb/graph/path",
    "GET /factordb/method/:method",
    "GET /factordb/history/:n",
    "GET /factordb/:n",
    "POST /v1/factordb/submit",
    "POST /v1/factordb/improve"
  ],
  "build_profile": "release",
  "environment": "production"
}
```

The information endpoint is public and exposes only non-sensitive application metadata. `environment` comes from the optional `LAB_API_ENV` deployment label and defaults to `unknown`; it must never contain secrets.

### Hash

Request:

```json
{
  "algorithm": "sha256",
  "data": "hello"
}
```

Response:

```json
{
  "algorithm": "sha256",
  "digest": "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
}
```

### HMAC

Request:

```json
{
  "algorithm": "sha256",
  "key": "secret",
  "data": "message"
}
```

Response:

```json
{
  "algorithm": "sha256",
  "mac": "8b5f48702995c1598c573db1e21866a9b825d4a794d169d7060a03605796360b"
}
```

Digest and MAC values are lowercase hexadecimal strings. Supported algorithms are exactly `sha256` and `sha512`.

### HMAC verification

Request:

```json
{
  "algorithm": "sha256",
  "key": "secret",
  "data": "message",
  "mac": "8b5f48702995c1598c573db1e21866a9b825d4a794d169d7060a03605796360b"
}
```

Response:

```json
{
  "algorithm": "sha256",
  "valid": true
}
```

Verification compares the decoded MAC using a constant-time equality operation. An invalid hexadecimal MAC is a `400 Bad Request`; a well-formed but incorrect MAC returns `200 OK` with `"valid": false`.

### Math & Number Theory (FoxMath Core)

All math endpoints accept either query parameters (`GET`) or a JSON payload (`POST`).

#### 1. Legendre Symbol (`/v1/math/legendre`)
Computes $(a/p)$ via Euler's criterion. Returns `1` (quadratic residue), `-1` (non-residue), or `0` ($a \equiv 0 \pmod p$).

```bash
# GET via query parameters
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/legendre?a=10&p=13"
# {"a":10,"p":13,"value":1}

# POST via JSON
curl -sS -H "content-type: application/json" \
  -d '{"a": 5, "p": 17}' \
  https://abhrankan.duckdns.org/crypto-api/v1/math/legendre
# {"a":5,"p":17,"value":-1}
```

#### 2. Jacobi Symbol (`/v1/math/jacobi`)
Generalizes the Legendre symbol $(a/p)$ to any positive odd integer $n$ via quadratic reciprocity in $O(\log n)$ without factoring $n$. Returns `1`, `-1`, or `0` ($\gcd(a, n) > 1$).

```bash
# GET via query parameters
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/jacobi?a=10&n=21"
# {"a":10,"n":21,"value":-1}

# POST via JSON
curl -sS -H "content-type: application/json" \
  -d '{"a": 2, "n": 15}' \
  https://abhrankan.duckdns.org/crypto-api/v1/math/jacobi
# {"a":2,"n":15,"value":1}
```

#### 3. Solovay–Strassen Primality Test (`/v1/math/solovay`)
Probabilistic primality test checking Euler's criterion $a^{(n-1)/2} \equiv (a/n) \pmod n$ for random bases $a$ across configurable rounds (default `20`). Detects Euler pseudoprimes and Carmichael numbers that evade naive Fermat tests.

```bash
# Solovay-Strassen test on prime 104729
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/solovay?n=104729&rounds=20"
# {"n":104729,"rounds":20,"is_prime":true}

# Solovay-Strassen test on Carmichael composite 561
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/solovay?n=561&rounds=20"
# {"n":561,"rounds":20,"is_prime":false}
```

#### 4. Modular Square Roots (`/v1/math/sqrtmod`)
Finds square roots modulo an odd prime $p$ via the Tonelli-Shanks algorithm ($O(\log p)$ fast path for $p \equiv 3 \pmod 4$).

```bash
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/sqrtmod?a=10&p=13"
```
```json
{
  "a": 10,
  "p": 13,
  "roots": [6, 7]
}
```

#### 5. Prime Factorization (`/v1/math/factor`)
Decomposes an integer $n \ge 1$ into sorted prime powers using trial division and Pollard's $\rho$ (Brent's variant) with deterministic Miller-Rabin primality verification.

```bash
# GET via query parameters
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/factor?n=360"

# POST via JSON
curl -sS -H "content-type: application/json" \
  -d '{"n": 360}' \
  https://abhrankan.duckdns.org/crypto-api/v1/math/factor
```
```json
{
  "n": 360,
  "factors": [
    {"prime": 2, "power": 3},
    {"prime": 3, "power": 2},
    {"prime": 5, "power": 1}
  ],
  "prime_factors": [2, 3, 5],
  "expression": "2^3 * 3^2 * 5",
  "is_prime": false
}
```

#### 6. Euler's Totient & Carmichael Function (`/v1/math/totient`)
Computes Euler's totient $\phi(n)$ (number of coprime residues $\le n$) and Carmichael's universal exponent $\lambda(n)$, and verifies whether $(\mathbb{Z}/n\mathbb{Z})^\times$ is cyclic.

```bash
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/totient?n=360"
```
```json
{
  "n": 360,
  "phi": 96,
  "lambda": 12,
  "is_cyclic": false
}
```

#### 7. Multiplicative Order & Primitive Roots (`/v1/math/order`)
Computes the exact multiplicative order $\mathrm{ord}_m(a)$ — the smallest $k \ge 1$ such that $a^k \equiv 1 \pmod m$ via prime-factor reduction over $\lambda(m)$. Automatically determines if $a$ is a primitive root modulo $m$.

```bash
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/order?a=3&m=7"
```
```json
{
  "a": 3,
  "m": 7,
  "order": 6,
  "is_primitive_root": true
}
```

#### 8. Discrete Logarithm (`/v1/math/dlog`)
Solves the discrete logarithm problem $g^x \equiv h \pmod p$ using Shanks' Baby-step Giant-step algorithm in $O(\sqrt{\mathrm{ord}_p(g)})$ time and space.

```bash
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/dlog?g=3&h=6&p=7"
```
```json
{
  "g": 3,
  "h": 6,
  "p": 7,
  "x": 3,
  "order": 6
}
```

#### 9. Classical Arithmetic Functions (`/v1/math/arith`, `/v1/math/mobius`, `/v1/math/sigma`, `/v1/math/tau`)
Computes foundational multiplicative number-theoretic functions over positive integers $n \ge 1$:
- **Möbius function $\mu(n)$**: Returns $(-1)^k$ for square-free $n$ with $k$ distinct prime factors, $0$ if $n$ has a squared prime factor, and $\mu(1) = 1$.
- **Sum of divisors $\sigma_k(n)$**: Computes $\sum_{d|n} d^k$ (defaults to $k=1$).
- **Divisor count $\tau(n)$**: Number of positive divisors of $n$.
- **Unified arithmetic suite (`/v1/math/arith`)**: Derives $\mu(n)$, $\sigma_k(n)$, and $\tau(n)$ simultaneously in a single request from a shared prime factorization of $n$.

```bash
# Unified arithmetic suite (evaluates mu, sigma_k, and tau in 1 request)
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/arith?n=12&k=1"
# {"n":12,"k":1,"mobius":0,"sigma":28,"tau":6}

# Individual endpoints
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/mobius?n=30"
# {"n":30,"value":-1}

curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/sigma?n=12"
# {"n":12,"k":1,"value":28}

curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/tau?n=12"
# {"n":12,"value":6}
```

#### 10. Chinese Remainder Theorem (`/v1/math/crt`)
Solves simultaneous congruences $x \equiv r_i \pmod{m_i}$ using Extended Euclidean GCD.

```bash
# Query params: r=2,3,2 & m=3,5,7
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/crt?r=2,3,2&m=3,5,7"

# JSON request:
curl -sS -H "content-type: application/json" \
  -d '{"remainders": [2, 3, 2], "moduli": [3, 5, 7]}' \
  https://abhrankan.duckdns.org/crypto-api/v1/math/crt
```
```json
{
  "remainders": [2, 3, 2],
  "moduli": [3, 5, 7],
  "x": 23,
  "modulus": 105
}
```

#### 11. Continued Fraction Expansion (`/v1/math/cf`)
Expands rational fraction $num/den$ into simple continued fraction terms and computes intermediate convergents.

```bash
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/cf?num=355&den=113"
```
```json
{
  "num": 355,
  "den": 113,
  "cf": [3, 7, 16],
  "convergents": [
    [3, 1],
    [22, 7],
    [355, 113]
  ]
}
```

#### 12. Elliptic Curve Point Addition & Multiplication (`/v1/math/ecadd`, `/v1/math/ecmul`)
Performs group operations over $\mathbb{F}_p$ for Weierstrass curves $y^2 \equiv x^3 + ax + b \pmod p$. Built-in presets: `toy97` and `toy193`. Returns `null` if the result is the point at infinity (identity).

```bash
# Scalar multiplication k·G on toy193
curl -sS -H "content-type: application/json" \
  -d '{"curve": "toy193", "k": 7}' \
  https://abhrankan.duckdns.org/crypto-api/v1/math/ecmul
```
```json
{
  "curve": "toy193",
  "k": 7,
  "point": [1, 59],
  "result": [66, 24],
  "result_on_curve": true
}
```

#### 13. Challenge Generator (`/v1/math/challenge`)
Generates seeded, reproducible practice problems for self-study and learning. Supports topics: `legendre`, `jacobi`, `sqrtmod`, `factor`, `totient`, `dlog`, `crt`, `ecdlp`, `rsa`, `dh`, `mersenne`, `perfect`, `pm1`, and `mixed`.

```bash
curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/challenge?topic=legendre&seed=42&count=1"
```
```json
{
  "topic": "legendre",
  "seed": 42,
  "count": 1,
  "problems": [
    {
      "topic": "legendre",
      "question": "Legendre symbol (10/13)",
      "answer": 1
    }
  ]
}
```

#### 14. Textbook RSA Cryptosystem (`/v1/math/rsa/*`)
End-to-end toy RSA workflows with configurable key sizes ($8 \le \text{bits} \le 62$), standard encryption/decryption, Chinese Remainder Theorem (CRT) acceleration, and educational modulus factorization attacks via Pollard $\rho$.

- **Key Generation (`/v1/math/rsa/keygen`)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/rsa/keygen?bits=32&seed=42"
  ```
  Returns `p`, `q`, `n`, `e`, `d`, `phi`, `lambda`, `dp`, `dq`, and `qinv`.

- **Encryption (`/v1/math/rsa/encrypt`)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/rsa/encrypt?m=42&e=65537&n=3233"
  ```
  Computes $c \equiv m^e \pmod n$.

- **Decryption (`/v1/math/rsa/decrypt`)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/rsa/decrypt?c=2557&d=2753&n=3233&p=61&q=53"
  ```
  Decrypts $m \equiv c^d \pmod n$ with optional CRT speedup when factors $p$ and $q$ are provided.

- **Modulus Factoring Attack (`/v1/math/rsa/crack`)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/rsa/crack?n=3233&e=17&c=2557"
  ```
  Recovers $p$, $q$, $\lambda(n)$, and private exponent $d$, decrypting ciphertext $c$ if provided.

#### 15. Diffie–Hellman Key Exchange (`/v1/math/dh/*`)
Textbook Diffie–Hellman protocol over $\mathbb{F}_p^*$ with key generation, shared secret derivation, and discrete logarithm cryptanalysis via BSGS.

- **Key Generation (`/v1/math/dh/keygen`)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/dh/keygen?p=23&g=5&private_key=6"
  ```
  Computes public key $A \equiv g^a \pmod p$ ($A = 8$).

- **Shared Secret Derivation (`/v1/math/dh/derive`)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/dh/derive?private_key=6&peer_public_key=19&p=23"
  ```
  Computes shared secret $S \equiv B^a \pmod p$ ($S = 2$).

- **Discrete Log Attack (`/v1/math/dh/crack`)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/dh/crack?g=5&public_key=8&p=23"
  ```
  Recovers private exponent $a = 6$ using the Baby-step Giant-step solver.

#### 16. Fermat's Difference of Squares & The Chamber of Primes (`/v1/math/fermat`, `/v1/math/chamber/ws`)
Fermat's difference of squares method expresses an odd composite integer $n$ as:

$$
n = x^2 - y^2 = (x - y)(x + y)
$$

Starting at $x = \lceil\sqrt{n}\rceil$, each attempt checks if $r = x^2 - n$ is a quadratic residue using a precomputed Legendre symbol sieve across 20 small primes ($3, 5, 7, \dots, 73$), eliminating $>99.999\%$ of non-squares in $O(1)$ operations before evaluating an exact integer square root.

- **REST Factorization (`/v1/math/fermat`)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/fermat?n=5959"
  ```
  Returns non-trivial factor pair $p = 59, q = 101$, $x = 80, y = 21$, step trace, and timing in microseconds.

- **WebSocket Real-Time Stream (`/v1/math/chamber/ws`)**:
  Interactive bidirectional streaming endpoint powering "The Chamber of Primes" frontend visualizer.
  - Client actions: `start` (`n`, `delay_ms`, `max_steps`), `pause`, `resume`, `step`, `speed` (`delay_ms`), `stop`.
  - Server event frames: `start`, `step` (with Legendre sieve filter info and rejection prime), `candidate`, `found`, `done`.

#### 17. Mersenne Primes & Lucas–Lehmer Primality Test (`/v1/math/mersenne`)
Mersenne numbers take the form $M_p = 2^p - 1$. A necessary condition for $M_p$ to be prime is that exponent $p$ is prime. The deterministic **Lucas–Lehmer primality test** evaluates the sequence:

$$
s_0 = 4, \quad s_i = s_{i-1}^2 - 2 \pmod{M_p}
$$

$M_p$ is prime if and only if $s_{p-2} \equiv 0 \pmod{M_p}$. Fast division-free modular reduction operates via bitwise shifts and masking: `X ≡ (X >> p) + (X & ((1 << p) − 1)) (mod Mp)`.

- **Single Exponent Primality Test (`p` parameter)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/mersenne?p=7"
  ```
  Response:
  ```json
  {
    "p": 7,
    "mp": "127",
    "p_is_prime": true,
    "is_prime": true,
    "bits": 7,
    "digits": 3,
    "perfect_number": "8128"
  }
  ```

- **Mersenne Primes Sequence Search (`limit` parameter)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/mersenne?limit=127"
  ```
  Response:
  ```json
  {
    "limit": 127,
    "primes": [2, 3, 5, 7, 13, 17, 19, 31, 61, 89, 107, 127]
  }
  ```

- **JSON POST Request**:
  ```bash
  curl -sS -H "Content-Type: application/json" \
    -d '{"p": 31}' \
    https://abhrankan.duckdns.org/crypto-api/v1/math/mersenne
  ```

#### 18. Euclid–Euler Perfect Numbers (`/v1/math/perfect`)
An integer $n$ is perfect if the sum of its proper divisors equals $n$ ($\sigma(n) = 2n$). By the Euclid–Euler theorem, an even integer is perfect if and only if it has the form:

$$
n = 2^{p-1}(2^p - 1)
$$

where $M_p = 2^p - 1$ is a Mersenne prime.

- **Check if Integer $n$ is Perfect (`n` parameter)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/perfect?n=8128"
  ```
  Response:
  ```json
  {
    "n": 8128,
    "is_perfect": true,
    "sigma": 16256
  }
  ```

- **Generate Even Perfect Number from Exponent $p$ (`p` parameter)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/perfect?p=7"
  ```
  Response:
  ```json
  {
    "p": 7,
    "perfect_number": "8128"
  }
  ```

- **Combined Verification & Generation**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/perfect?n=28&p=3"
  ```
  Response:
  ```json
  {
    "n": 28,
    "is_perfect": true,
    "sigma": 56,
    "p": 3,
    "perfect_number": "28"
  }
  ```

#### 19. Pollard's p − 1 Factorization (`/v1/math/pm1`)
John Pollard's 1974 special-purpose integer factorization algorithm exploits composite numbers $n$ having a prime factor $p$ such that $p - 1$ is $B_1$-powersmooth (all prime powers $q^k \mid (p - 1)$ satisfy $q^k \le B_1$). By Fermat's Little Theorem, $a^{p-1} \equiv 1 \pmod p$, so $a^M \equiv 1 \pmod p$ for $M = \mathrm{lcm}(1, 2, \dots, B_1)$, allowing recovery of factor $p$ via $\gcd(a^M - 1, n)$.

An optimized Stage 2 checks primes $q \in (B_1, B_2]$ using prime differences $d = q_{i+1} - q_i$, catching factors where $p - 1 = m \cdot q$ with $m$ $B_1$-powersmooth and $q \le B_2$.

- **Stage 1 Smooth Factorization (`n` and `b1` parameters)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/pm1?n=1393429&b1=20"
  ```
  Response:
  ```json
  {
    "n": 1393429,
    "factor": 1009,
    "cofactor": 1381,
    "success": true,
    "stage": 1,
    "b1": 20,
    "b2": 200,
    "base": 2,
    "p_minus_1": 1008,
    "p_minus_1_factors": [
      {"prime": 2, "power": 4},
      {"prime": 3, "power": 2},
      {"prime": 7, "power": 1}
    ],
    "p_minus_1_expression": "2^4 * 3^2 * 7",
    "steps": 8,
    "message": "Found non-trivial factor p = 1009 in Stage 1 at prime 7",
    "elapsed_us": 14
  }
  ```

- **Two-Stage Pollard p − 1 (`b2` parameter)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/pm1?n=1407239&b1=2&b2=600"
  ```
  Response:
  ```json
  {
    "n": 1407239,
    "factor": 1019,
    "cofactor": 1381,
    "success": true,
    "stage": 2,
    "b1": 2,
    "b2": 600,
    "base": 2,
    "p_minus_1": 1018,
    "p_minus_1_factors": [
      {"prime": 2, "power": 1},
      {"prime": 509, "power": 1}
    ],
    "p_minus_1_expression": "2 * 509",
    "steps": 104,
    "message": "Found non-trivial factor p = 1019 in Stage 2 at prime 509",
    "elapsed_us": 48
  }
  ```

- **JSON POST Request**:
  ```bash
  curl -sS -H "Content-Type: application/json" \
    -d '{"n": 1012173119, "b1": 50}' \
    https://abhrankan.duckdns.org/crypto-api/v1/math/pm1
  ```

#### 20. Lenstra's Elliptic Curve Factorization (`/v1/math/ecm`)
Hendrik Lenstra's 1987 elliptic curve factorization algorithm (ECM) is a sub-exponential integer factorization method that generalizes Pollard's p − 1 algorithm. While Pollard's p − 1 algorithm is constrained by the fixed multiplicative group $(\mathbb{Z}/p\mathbb{Z})^\times$ of order $p - 1$, ECM replaces this with the group of points on a randomly chosen elliptic curve $E(\mathbb{F}_p)$.

By Hasse's Theorem, the curve group order satisfies:

$$p + 1 - 2\sqrt{p} \le |E(\mathbb{F}_p)| \le p + 1 + 2\sqrt{p}$$

If $|E(\mathbb{F}_p)|$ is not smooth for one curve, ECM selects another independent random curve. In projective/affine point addition modulo $n$, computing $(x_2 - x_1)^{-1} \pmod n$ fails whenever $\gcd(x_2 - x_1, n) > 1$, instantly yielding a non-trivial factor of $n$.

- **Two-Stage ECM with Stage 1 and Stage 2 bounds (`b1`, `b2`, `curves`, `seed`)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/ecm?n=1393429&b1=50&curves=10&seed=42"
  ```
  Response:
  ```json
  {
    "n": 1393429,
    "factor": 1009,
    "cofactor": 1381,
    "success": true,
    "curve_index": 1,
    "curves_tested": 1,
    "stage": 1,
    "b1": 50,
    "b2": 500,
    "a": 646064,
    "b": 784997,
    "steps": 15,
    "message": "Found non-trivial factor p = 1009 on curve 1 in Stage 1 at prime 3",
    "elapsed_us": 12
  }
  ```

- **Factoring non-smooth p − 1 composites (e.g. Stage 2)**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/ecm?n=1042387&b1=50&b2=200&curves=10&seed=42"
  ```
  Response:
  ```json
  {
    "n": 1042387,
    "factor": 701,
    "cofactor": 1487,
    "success": true,
    "curve_index": 1,
    "curves_tested": 1,
    "stage": 2,
    "b1": 50,
    "b2": 200,
    "a": 543688,
    "b": 428154,
    "steps": 48,
    "message": "Found non-trivial factor p = 701 on curve 1 in Stage 2 at prime 61",
    "elapsed_us": 25
  }
  ```

- **JSON POST Request**:
  ```bash
  curl -sS -H "Content-Type: application/json" \
    -d '{"n": 2369625997, "b1": 500, "b2": 2000, "curves": 20, "seed": 42}' \
    https://abhrankan.duckdns.org/crypto-api/v1/math/ecm
  ```

#### 21. Dixon's Random Squares Factorization (`/v1/math/dixon`)
John Dixon's 1981 algorithm is the prototype of all modern sub-exponential general-purpose integer factorization algorithms (including the Quadratic Sieve and the General Number Field Sieve). Unlike special-purpose algorithms (Pollard $\rho$, Fermat, Pollard $p-1$, ECM) whose complexity depends on the size or structure of the factor $p$, Dixon's algorithm has sub-exponential complexity depending solely on $n$:

$$L_n[1/2, \sqrt{2}] = \exp\left((1 + o(1))\sqrt{2 \ln n \ln \ln n}\right)$$

The algorithm operates in three stages:
1. **Factor Base Construction**: Generates a factor base $F = \{-1, 2\} \cup \{p \le B \mid \left(\frac{n}{p}\right) = 1\}$. Primes for which $n$ is a quadratic non-residue are filtered out via Euler's criterion.
2. **Relation Generation**: For $x = \lceil\sqrt{n}\rceil + 1, \lceil\sqrt{n}\rceil + 2, \dots$, evaluates centered residues $r \equiv x^2 \pmod n$ and checks for $B$-smoothness over $F$.
3. **Linear Algebra over $\mathbb{F}_2$**: Forms the exponent parity matrix over the Galois field $\mathbb{F}_2$. Gaussian elimination extracts null-space combinations whose product yields congruent squares $X^2 \equiv Y^2 \pmod n$. Non-trivial factors are obtained via $\gcd(|X - Y|, n)$.

- **GET Request**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/dixon?n=84923&b=30"
  ```
  Response:
  ```json
  {
    "n": 84923,
    "factor": 163,
    "cofactor": 521,
    "success": true,
    "b": 30,
    "factor_base_size": 4,
    "relations_needed": 14,
    "relations_found": 14,
    "x": 505,
    "y": 16,
    "congruence": "505² ≡ 16² (mod 84923)",
    "steps": 14,
    "message": "Found factor p = 163 via congruent squares 505² ≡ 16² (mod 84923)",
    "elapsed_us": 68
  }
  ```

- **JSON POST Request**:
  ```bash
  curl -sS -H "Content-Type: application/json" \
    -d '{"n": 1042387, "b": 50}' \
    https://abhrankan.duckdns.org/crypto-api/v1/math/dixon
  ```

#### 22. Quadratic Sieve (QS) Factorization (`/v1/math/qs`)
Carl Pomerance's 1981 Quadratic Sieve algorithm is the fastest general-purpose integer factorization algorithm for composites up to 100 decimal digits. It optimizes Dixon's random squares method by systematically replacing trial division with a polynomial sieve over an array $x \in [-M, M]$:

$$
Q(x) = (x + \lfloor\sqrt{n}\rfloor)^2 - n
$$

The algorithm operates in four stages:
1. **Factor Base Construction**: Forms $F = \{-1, 2\} \cup \{p \le B \mid (n/p) = 1\}$, filtering out primes for which $n$ is a quadratic non-residue.
2. **Tonelli–Shanks Sieve Initialization**: For each odd prime $p \in F$, computes the two roots of $(x + \lfloor\sqrt{n}\rfloor)^2 \equiv n \pmod p$ via modular square root.
3. **Logarithmic Sieve**: Initializes an array of size $2M + 1$ with approximations of $\log_2 |Q(x)|$. For each factor base prime $p$, walks through arithmetic progressions $r + k p$ across the sieve interval, subtracting $\log_2 p$. Array cells falling below threshold indicate candidate $B$-smooth values of $Q(x)$.
4. **Linear Algebra over $\mathbb{F}_2$**: Forms the exponent parity matrix and extracts null-space vectors using Gaussian elimination over $\mathbb{F}_2$. Combines smooth relations into congruent squares $X^2 \equiv Y^2 \pmod n$ to reveal non-trivial factors via $\gcd(|X - Y|, n)$.

Parameters:
- `n` (integer, required): composite integer to factor ($n \ge 4$).
- `b` (integer, optional, default: 60): smoothness bound $B$ ($10 \le B \le 5000$).
- `m` (integer, optional, default: 3000): sieve radius $M$ defining interval $[-M, M]$ (100 ≤ m ≤ 100,000).

- **GET Request**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/qs?n=84923&b=60&m=3000"
  ```
  Response:
  ```json
  {
    "n": 84923,
    "factor": 163,
    "cofactor": 521,
    "success": true,
    "b": 60,
    "m": 3000,
    "factor_base_size": 8,
    "relations_needed": 18,
    "relations_found": 18,
    "x": 84625,
    "y": 20021,
    "congruence": "84625² ≡ 20021² (mod 84923)",
    "candidates_checked": 168,
    "message": "Found factor p = 163 via quadratic sieve congruence 84625² ≡ 20021² (mod 84923)",
    "elapsed_us": 1631
  }
  ```

- **JSON POST Request**:
  ```bash
  curl -sS -H "Content-Type: application/json" \
    -d '{"n": 1042387, "b": 60, "m": 3000}' \
    https://abhrankan.duckdns.org/crypto-api/v1/math/qs
  ```

#### 23. Shanks's Square Forms Factorization (`/v1/math/squfof`)
Daniel Shanks's 1975 Square Forms Factorization algorithm (SQUFOF) is an unconditionally deterministic $O(n^{1/4})$ integer factorization method operating in the infrastructure of binary quadratic forms of discriminant $D = k n$. SQUFOF is widely used in production algebra systems (such as `msieve` and PARI/GP) as the primary factoring workhorse for 64-bit cofactors before launching general sieves.

The algorithm executes in two cycles:
1. **Cycle 1 (Square Form Search)**: Computes continued-fraction-like reductions of the principal form of discriminant $D = k n$. At even step indices, checks whether $Q_i$ is a perfect square $r^2$.
2. **Cycle 2 (Ambiguous Form Inversion)**: Initializes an inverse form from the square root form $(r, P, \dots)$ and marches through reduced forms until reaching an ambiguous form where $P_0 = P_1$. The non-trivial factor is recovered as $\gcd(n, P_1)$.

Parameters:
- `n` (integer, required): composite integer to factor ($n \ge 4$).
- `max_steps` (integer, optional, default: 50000): maximum reduction steps allowed per multiplier (1 ≤ max_steps ≤ 500,000).

- **GET Request**:
  ```bash
  curl -sS "https://abhrankan.duckdns.org/crypto-api/v1/math/squfof?n=84923"
  ```
  Response:
  ```json
  {
    "n": 84923,
    "factor": 163,
    "cofactor": 521,
    "success": true,
    "multiplier": 1,
    "cycle1_steps": 4,
    "cycle2_steps": 2,
    "square_q": 1156,
    "sqrt_q": 34,
    "message": "Found non-trivial factor p = 163 via SQUFOF (multiplier k = 1, cycle 1 = 4 steps, cycle 2 = 2 steps)",
    "elapsed_us": 25
  }
  ```

- **JSON POST Request**:
  ```bash
  curl -sS -H "Content-Type: application/json" \
    -d '{"n": 1042387}' \
    https://abhrankan.duckdns.org/crypto-api/v1/math/squfof
  ```

## Limits and status codes

- Request bodies are limited to 64 KiB.
- Each textual input (`data`, `key`, and `mac`) is limited to 32 KiB.
- Discrete-log requests (`/v1/math/dlog` and `/v1/math/dh/crack`) build a table of up to about 136 MiB, so they run **one at a time**, off the request threads. Others queue for up to 15 seconds, then receive `503`. This keeps peak memory near one table whatever the request rate, and other endpoints stay responsive.
- `200 OK`: successful health, hash, generation, verification, or math calculation request.
- `400 Bad Request`: unsupported algorithm, malformed MAC, invalid query parameters, or mathematical domain error (e.g., $p$ not an odd prime, quadratic non-residue in modular square roots, inconsistent CRT system, zero denominator, or negative scalar $k$).
- `415 Unsupported Media Type`: operation request does not use `application/json`.
- `401 Unauthorized`: missing or invalid Basic Auth at Nginx for protected operations.
- `413 Payload Too Large`: body or textual input exceeds its limit.
- `404 Not Found`: route does not exist.
- `503 Service Unavailable`: a discrete-log request waited 15 seconds for its turn; retry shortly.

## Local development

With Rust and Cargo installed:

```bash
cargo test
cargo run

# Health & metadata
curl -sS http://127.0.0.1:8089/health
curl -sS http://127.0.0.1:8089/v1/info

# Cryptographic primitives (direct to local service; no Basic Auth required)
curl -sS -H 'content-type: application/json' \
  -d '{"algorithm":"sha256","data":"hello"}' \
  http://127.0.0.1:8089/v1/hash

# Number theory & elliptic curves (GET or POST)
curl -sS "http://127.0.0.1:8089/v1/math/sqrtmod?a=10&p=13"
curl -sS -H 'content-type: application/json' \
  -d '{"curve":"toy193","k":7}' \
  http://127.0.0.1:8089/v1/math/ecmul
```

Authentication (HTTP Basic Auth) is enforced exclusively upstream at Nginx for production deployments (`/crypto-api/`). When hitting `127.0.0.1:8089` directly during local development, no credentials are required.

The service is intentionally not a wallet, miner, exchange, payment processor, or key-management system. Do not send private keys or production secrets to it.

## FactorDB Knowledge Graph & Learning Platform

`crypto-lab` includes a zero-JS, server-rendered FactorDB explorer and computational number theory curriculum under `/factordb`:

- **Explorer & Analytics**: `/factordb`, `/factordb/dashboard`, `/factordb/highlights`, `/factordb/recent`, `/factordb/partially-factored`, `/factordb/completions`, `/factordb/largest`, `/factordb/methods`, `/factordb/method/:method`, `/factordb/:n`, `/factordb/history/:n`
- **Curated Content**: `/factordb/collections` (`mersenne`, `rsa` through `RSA-155`, `fermat`, `cunningham` with `P`/`PRP`/`CF`/`FF` lifecycle spotlight), `/factordb/topics` (`rsa`, `fermat`, `mersenne`, `cunningham`, `qs`, `gnfs`, `ecm`, `pollard-p1`, `pollard`, `squfof`, `dixon`)
- **Adaptive Research Workspaces**: `/factordb/workspaces` and `/factordb/workspaces/:slug` (`rsa`, `gnfs`, `ecm`, `fermat`, `mersenne`, `cunningham`). Add `?level=beginner|intermediate|advanced` to curate starting records, order topics, adjust timeline depth, and rank explainable `+3 Level Fit` follow-ups. Cunningham includes a FactorDB status lifecycle guide.
- **Research Workbench (Phase 11.0)**: `/factordb/workbench/:slug` (`gnfs`, `ecm`, `rsa`, `fermat`, `mersenne`, `cunningham`). Builds a level-aware research dossier from the same graph-linked records, topics, guides, collections, milestones, missions, and comparisons, with scored, explainable next steps. Entry links are integrated into the Knowledge Map, related workspaces, guides, tracks, missions, and Recommendation Engine.
- **Cross-Workspace Research Network (Phase 11.1)**: Each workbench ranks related dossiers from shared topics, records, collections, methods, guides, missions, and exploration paths, with a graph-centrality bonus. The Knowledge Map ranks the RSA, GNFS, and ECM hubs by their aggregate relationship scores; links preserve `?level=beginner|intermediate|advanced`.
- **Adaptive Learning Tracks**: `/factordb/tracks` and `/factordb/tracks/:slug` (`foundations`, `factorization`, `rsa-gnfs`). Prerequisite-driven tracks reorder topics and benchmark records by beginner, intermediate, or advanced difficulty, then adapt graph-ranked follow-ups with an explainable `+3 Level Fit` score.
- **Personalized Exploration Journeys**: `/factordb/explore/journey`. A zero-JS, shareable GET form assembles ordered routes for cryptography, factorization, prime discovery, or number theory by interest, time depth, and difficulty (`beginner`, `intermediate`, `advanced`).
- **Difficulty-Aware Recommendations**: `/factordb/topics/:slug?level=...`, `/factordb/:n?level=...`, `/factordb/missions?level=...`, and `/factordb/map?level=...` expose level selectors and explainable, difficulty-matched graph recommendations.
- **Learning & Exploration**:
  - `/factordb/learn` — 7-lesson Foundations curriculum with difficulty badges, challenges, `<details>` reveal-answer blocks, hints, and `foxmath` exercises
  - `/factordb/learn/advanced` — 7-lesson Advanced Factoring Track (`Pollard Rho` → `GNFS`) + interactive algorithm-selection Case Studies
  - `/factordb/timeline` — Historical Breakthroughs Timeline (`1732 F5` → `2004 RSA-150`)
  - `/factordb/compare` — Side-by-Side Algorithm Comparisons (`Rho vs p−1`, `p−1 vs ECM`, `Dixon vs QS`, `QS vs GNFS`)
  - `/factordb/explore/which-algorithm` — Zero-JS Algorithm Selection Wizard
  - `/factordb/explore/recommend` — Contextual graph recommendations with adaptive scoring
  - `/factordb/explore/journey?interest=cryptography&depth=deep&difficulty=advanced` — Personalized, bookmarkable exploration journey
  - `/factordb/guides` & `/factordb/guides/:slug` — Guided Research Paths (`rsa`, `ecm`, `gnfs`)
  - `/factordb/missions` — Research Missions (`RSA-140`, `ECM vs p−1`, `Euler -> Cunningham`) & `M127` Guided Investigation
  - `/factordb/paths` — Curated Exploration Paths (`Cryptography`, `Factorization`, `Prime Discovery`, `Fermat & Cunningham`)
  - `/factordb/map` — Central Knowledge Map across collections, topics, methods, records, and learning journeys
  - `/factordb/graph` (`?node=...&level=...`) — Zero-JS Research Graph Navigator across workbenches, topics, methods, records, guides, missions, and tracks with an inline SVG neighborhood diagram, explainable connection scores, and suggested research trails
  - `/factordb/graph/path` (`?from=...&to=...&level=...`) — Zero-JS Research Graph Path Finder computing shortest highest-weighted routes between any two graph nodes with SVG route highlighting and hop-by-hop score explanations

### Release Verification

The current release is `0.35.0` and adds Stage 2 (`b2`) large-prime continuation for Williams's $p+1$ factorization (`GET, POST /v1/math/pp1`), building on `v0.34.1` discrete-log concurrency serialization (`503` queue timeout) alongside Phase 12.3 Zero-JS SVG Research Graph Visualization, Phase 12.2 Research Graph JSON API (`/v1/factordb/graph`), Phase 12.1 Research Graph Path Finder (`/factordb/graph/path`), Research Graph Navigator, Cross-Workspace Research Network, Research Workbench, Adaptive & Expanded Research Workspaces, Adaptive Difficulty, Personalized Exploration Journeys, Adaptive Learning Tracks, and Contextual Recommendation Scoring:

```bash
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

The release suite currently contains 82 Rust tests, including zero-JS SVG neighborhood and path highlighting diagrams, Research Graph JSON API (`catalog`, `node`, and `path` modes), Research Graph Path Finder, Research Graph Navigator node/trail exploration, workspace and workbench rendering, cross-workbench scoring, adaptive tracks, personalized journeys, and difficulty-aware recommendations. Live public routes should respond successfully at:

- `/crypto-api/factordb/workspaces`
- `/crypto-api/factordb/workspaces/gnfs`
- `/crypto-api/factordb/workspaces/ecm`
- `/crypto-api/factordb/workspaces/rsa`
- `/crypto-api/factordb/workspaces/fermat?level=beginner`
- `/crypto-api/factordb/workspaces/mersenne?level=intermediate`
- `/crypto-api/factordb/workspaces/cunningham?level=advanced`
- `/crypto-api/factordb/workbench/gnfs?level=advanced`
- `/crypto-api/factordb/workbench/ecm?level=beginner`
- `/crypto-api/factordb/workbench/rsa?level=advanced`
- `/crypto-api/factordb/workbench/fermat`
- `/crypto-api/factordb/workbench/mersenne?level=intermediate`
- `/crypto-api/factordb/workbench/cunningham?level=advanced`
- `/crypto-api/factordb/tracks`
- `/crypto-api/factordb/tracks/foundations`
- `/crypto-api/factordb/tracks/factorization`
- `/crypto-api/factordb/tracks/rsa-gnfs`
- `/crypto-api/factordb/explore/journey?interest=primes&depth=quick`
- `/crypto-api/factordb/map?level=advanced`
- `/crypto-api/factordb/graph?node=workbench:gnfs&level=advanced`
- `/crypto-api/factordb/graph/path?from=record:F6&to=topic:ecm&level=intermediate`
- `/crypto-api/v1/factordb/graph?node=workbench:gnfs&level=advanced`

### Snapshot Persistence

FactorDB records persist atomically to JSON using the following path precedence:

1. `CRYPTO_LAB_FACTORDB_PATH` (explicit override)
2. `/var/lib/crypto-lab/factordb.json` (when `/var/lib/crypto-lab` exists)
3. `$LOCALAPPDATA/crypto-lab/factordb.json` (Windows)
4. `$XDG_DATA_HOME/crypto-lab/factordb.json` (Linux / Termux)
5. `$HOME/.local/share/crypto-lab/factordb.json` (fallback)

If persistence fails at runtime, the error is logged to stderr while the in-memory database continues serving requests.

## Nginx routing

A representative location configuration from the production server (`/etc/nginx/conf.d/abhrankan.conf`) is:

```nginx
location = /crypto-api/health {
    proxy_pass http://127.0.0.1:8089/health;

    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;

    proxy_connect_timeout 5s;
    proxy_read_timeout 30s;
    proxy_send_timeout 30s;
}

location = /crypto-api/v1/info {
    proxy_pass http://127.0.0.1:8089/v1/info;

    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;

    proxy_connect_timeout 5s;
    proxy_read_timeout 30s;
    proxy_send_timeout 30s;
}

# Optional: expose math endpoints publicly for educational tools / playgrounds
location /crypto-api/v1/math/ {
    proxy_pass http://127.0.0.1:8089/v1/math/;

    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;

    proxy_connect_timeout 5s;
    proxy_read_timeout 30s;
    proxy_send_timeout 30s;
}

# Public FactorDB read endpoints and educational HTML routes; submit & improve require auth_basic below
location ~ ^/crypto-api/(v1/factordb/(lookup|status|history|stats|recent|methods|completions|dashboard)|factordb(/(recent|partially-factored|completions|largest|random|methods|dashboard|highlights|timeline|compare|missions|paths|map|workspaces(/[a-zA-Z0-9_-]+)?|workbench/[a-zA-Z0-9_-]+|tracks(/[a-zA-Z0-9_-]+)?|explore/(which-algorithm|recommend|journey)|guides(/[a-zA-Z0-9_-]+)?|learn(/advanced)?|collections(/[a-zA-Z0-9_-]+)?|topics(/[a-zA-Z0-9_-]+)?|method/[a-zA-Z0-9_-]+|history/[0-9]+|[0-9]+))?)$ {
    rewrite ^/crypto-api(/.*)$ $1 break;
    proxy_pass http://127.0.0.1:8089;

    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;

    proxy_connect_timeout 5s;
    proxy_read_timeout 30s;
    proxy_send_timeout 30s;
}

location /crypto-api/ {
    auth_basic "crypto-lab";
    auth_basic_user_file /etc/nginx/status.htpasswd;

    proxy_pass http://127.0.0.1:8089/;

    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;

    proxy_connect_timeout 5s;
    proxy_read_timeout 30s;
    proxy_send_timeout 30s;
}
```

The exact health and info matches keep `/crypto-api/health` and `/crypto-api/v1/info` unauthenticated (as well as `/crypto-api/v1/math/` if exposed publicly). The trailing slash on the authenticated location preserves the backend route shape: `/crypto-api/v1/hash` becomes `/v1/hash`.

## systemd

Install `crypto-lab.service` as `/etc/systemd/system/crypto-lab.service`, then run:

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now crypto-lab
sudo systemctl status crypto-lab --no-pager
```

The unit binds the service to localhost and applies process, filesystem, and network hardening. Build the release binary with `cargo build --release` and install it at `/usr/local/bin/crypto-lab`.
