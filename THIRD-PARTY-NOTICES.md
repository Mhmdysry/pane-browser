# Third-Party Notices

Pane Browser ports browser architecture concepts, lazy tab lifecycle patterns,
and WebKit content-blocker rules (`Shield` and YouTube ad-filter rules) from
**Search** (<https://github.com/driceroland/Search>).

Per Search's README, the name "Search" and its application icon belong to
Office Commun and are not used by Pane Browser.

---

## Search

```text
MIT License

Copyright (c) 2026 Office Commun

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Linux runtime and imports

Pane links to GTK4, WebKitGTK, SQLite and [libfido2](https://github.com/Yubico/libfido2) provided by the operating system. Their license files ship with the respective system packages. Browser profile import uses [rusqlite](https://github.com/rusqlite/rusqlite) under the MIT license. [zeroize](https://github.com/RustCrypto/utils/tree/master/zeroize) is available under MIT or Apache-2.0. Cargo.lock identifies the resolved Rust dependencies for each build.
