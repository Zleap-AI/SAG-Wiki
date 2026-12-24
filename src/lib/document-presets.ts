// Document-only adaptations. Upstream revisions and licenses: public/document-theme-notices.txt.
const vue=`
 body{font-family:"Source Sans Pro","PingFang SC",sans-serif;line-height:1.6}
 p{line-height:1.7;word-spacing:.05em}
 a{color:#42b983;font-weight:600;text-decoration:none}
 h1{font-size:2.2em;line-height:1.3;padding-bottom:.4em}
 h2{font-size:1.75em;padding-bottom:.4em;border-bottom:1px solid var(--rule)}
 h3{font-size:1.4em}
 blockquote{color:inherit;border-left:4px solid #42b983;padding:.6em 1em;background:rgba(66,185,131,.1)}
 code,pre{font-family:"Roboto Mono",monospace;background-color:var(--code-bg)}
 code{color:var(--inline)} pre code{color:inherit;background:transparent}
 td,th{border-color:var(--rule)} th,tr:nth-child(even){background-color:var(--code-bg)}`;

const drake=`
 body{font-family:system-ui,sans-serif;line-height:1.8}
 h1,h2,h3,h4,strong{color:var(--title)} h1{font-size:2.1em} h2{font-size:1.8em} h3{font-size:1.4em}
 a{color:var(--accent)} blockquote{padding:10px 16px;border:none;border-radius:4px;background-color:var(--quote-bg);color:var(--quote,inherit)}
 code{color:var(--accent)} pre{color:var(--code-color,inherit);background-color:var(--code-bg)}
 pre code{color:inherit;background:transparent}
 td,th{border-color:var(--rule)} th,tr:nth-child(even){background-color:var(--table-bg)}`;

export const presets:Record<string,string>={
 AMatriz:`
 body{background:#000;color:#00e63a;font-family:"SFMono-Regular",Consolas,"Liberation Mono","PingFang SC",monospace;line-height:1.75}
 h1,h2,h3,h4,h5,h6,strong{color:#00ff41;font-weight:700;line-height:1.35}
 h1{font-size:2.1em;border-bottom:2px solid #00ff41;padding-bottom:.25em}
 h2{font-size:1.6em;color:#62ff92} h3{font-size:1.3em}
 a{color:#80ffb4} hr{border-color:#00ad30}
 blockquote{background:#001a00;color:#92ffaf;border-left:3px solid #00ff41;padding:.5em 1em}
 pre,code{background:#001a00;color:#62ff92;border:1px solid #007323;font-family:inherit}
 code{font-size:.92em} pre code{background:transparent;border:0}
 th p,td p,blockquote p{margin:0}
 th,td{border-color:#008427;padding:.5em .8em} th{background:#00350d;color:#62ff92}
 tr:nth-child(even) td{background:#001400}`,
 GitHub:`
 body{background:#fff;color:#333;font-family:"Open Sans","Helvetica Neue",Arial,"PingFang SC",sans-serif;line-height:1.6}
 h1,h2,h3,h4,h5,h6{font-weight:700;line-height:1.4;margin:1em 0 .5em}
 h1:first-child,h2:first-child{margin-top:0}
 h1,h2{border-bottom:1px solid #eee;padding-bottom:.25em;line-height:1.22}
 h1{font-size:2.25em} h2{font-size:1.75em} h3{font-size:1.5em} h4{font-size:1.25em} h6{color:#777}
 a{color:#4183c4} hr{border-color:#e7e7e7}
 blockquote{border-left:4px solid #dfe2e5;padding-left:1em;color:#777}
 code,pre{background:#f8f8f8;border:1px solid #e7eaed;border-radius:3px}
 code{background:#f3f4f4;font-size:.9em;padding:0 .2em} pre code{background:transparent;border:0;padding:0}
 th p,td p{margin:0}
 th,td{padding:.375em .8em;border-color:#dfe2e5} th{font-weight:700}
 th,tr:nth-child(even) td{background:#f8f8f8}`,
 Vue:vue+`
 body{background:#fff;color:#34495e;--inline:#e96900;--rule:#ddd;--code-bg:#f8f8f8} blockquote{color:#777}`,
 'Vue Dark':vue+`
 body{background:#1f1f1f;color:#eee;--inline:#ff9c59;--rule:#424242;--code-bg:#191919}`,
 Purple:`
 body{background:#fff;color:#444;line-height:1.6;font-family:"Open Sans","PingFang SC",sans-serif}
 h1,h2,h3,h4{color:#8064a9;font-weight:normal} h1{text-align:center;line-height:1.5}
 h2{padding-left:.4em;border-left:.4em solid #8064a9;border-bottom:1px solid #8064a9}
 a{color:#2aa899} code,pre{color:#745fb5;background:#f4f2f9}
 blockquote{border-left:.3em solid rgba(116,95,181,.2);padding-left:1em;color:#666}
 th{background:#f4f2f9} td,th{border-color:#e7e7e7}`,
 Drake:drake+`
 body{background:#fff;color:#333;--title:#273849;--accent:#d63200;--quote-bg:#fdefee;--code-bg:#2b2b2b;--code-color:#a9b7c6;--rule:#dfe2e5;--table-bg:#f8f8f8}`,
 'Drake Google':drake+`
 body{background:#fff;color:#202124;--title:#202124;--accent:#1769e0;--quote-bg:#e5f4fd;--quote:#275796;--code-bg:#f8f9fa;--code-color:#3a474e;--rule:#dadce0;--table-bg:#f1f3f4}`,
 'Drake Juejin':drake+`
 body{background:#fff;color:#333;--title:#135ce0;--accent:#036aca;--quote-bg:#fff9f9;--quote:#595959;--code-bg:#2b2b2b;--code-color:#a9b7c6;--rule:#dfe2e5;--table-bg:#f6f8fa}`,
 'Drake Material':drake+`
 body{background:#283237;color:#b3bec4;--title:#bbc6d2;--accent:#66c8ba;--quote-bg:#364149;--code-bg:#1b2529;--rule:#43565f;--table-bg:#2e3a40}`,
 'Drake Ayu':drake+`
 body{background:#20242f;color:#b0b1ac;--title:#cbcdbf;--accent:#fc6;--quote-bg:rgba(255,204,102,.05);--code-bg:#151924;--rule:#424856;--table-bg:#1a1e29}`
};
