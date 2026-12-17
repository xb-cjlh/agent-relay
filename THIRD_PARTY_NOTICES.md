# Third-party notices

Relay is distributed under the [MIT License](LICENSE). Dependencies and bundled assets retain their own licenses.

- **Idiomorph 0.8.0** — Big Sky Software, Zero-Clause BSD. File previews use the upstream DOM morphing library without modifying its code. The bundle is in `relayctl/static/vendor/idiomorph-0.8.0.min.js`; its license is preserved in [`idiomorph.LICENSE`](relayctl/static/vendor/idiomorph.LICENSE). Source: https://github.com/bigskysoftware/idiomorph.

- **SparkMD5** — André Cruz and contributors, WTFPL Version 2. The bundled browser library is in `relayctl/static/vendor/spark-md5.min.js`; its full license is preserved in [`spark-md5.LICENSE`](relayctl/static/vendor/spark-md5.LICENSE). Source: https://github.com/satazor/js-spark-md5.
- **markdown-it 15.0.3** — Vitaly Puzrin, Alex Kocharin and contributors, MIT. The bundled browser library is in `relayctl/static/vendor/markdown-it.min.js`; its license and the licenses of its bundled dependencies are preserved in [`markdown-it.LICENSE`](relayctl/static/vendor/markdown-it.LICENSE). Source: https://github.com/markdown-it/markdown-it.
- **KaTeX 0.19.1** — Khan Academy and contributors, MIT. The browser renderer, stylesheet and fonts are bundled in `relayctl/static/vendor/katex-0.19.1/`; the full license is preserved in [`LICENSE`](relayctl/static/vendor/katex-0.19.1/LICENSE). Source: https://github.com/KaTeX/KaTeX.
- **markdown-it-texmath 1.0.0** — Stefan Goessner, MIT. The bundled parser is in `relayctl/static/vendor/markdown-it-texmath-1.0.0.js`; the full license is preserved in [`markdown-it-texmath.LICENSE`](relayctl/static/vendor/markdown-it-texmath.LICENSE). Source: https://github.com/goessner/markdown-it-texmath.
- **Gorilla WebSocket** — Gorilla WebSocket authors, BSD-2-Clause. The dependency is declared in `go.mod`; source and license: https://github.com/gorilla/websocket.
- Java dependencies are declared in `server/pom.xml` and resolved by Maven with their original licenses, including Spring Boot, Spring Security Crypto, MySQL Connector/J, Flyway, Alibaba Cloud OSS SDK and their transitive dependencies.

Codex and Claude Code are external tools installed and authenticated separately by the device owner. Their binaries and model credentials are not bundled with Relay. Those product names belong to their respective owners; this project is independent.

## Gorilla WebSocket license

Copyright (c) 2013 The Gorilla WebSocket Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

  Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

  Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## fsnotify license

Copyright © 2012 The Go Authors. All rights reserved.
Copyright © fsnotify Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.
* Redistributions in binary form must reproduce the above copyright notice, this
  list of conditions and the following disclaimer in the documentation and/or
  other materials provided with the distribution.
* Neither the name of Google Inc. nor the names of its contributors may be used
  to endorse or promote products derived from this software without specific
  prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## Go system packages license

Copyright (c) 2009 The Go Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * Neither the name of Google Inc. nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## js-sha256 0.11.1

The browser attachment hashing worker uses [js-sha256](https://github.com/emn178/js-sha256), by Chen, Yi-Cyuan, under the MIT license. The bundled license is at `relayctl/static/vendor/js-sha256.LICENSE`.
