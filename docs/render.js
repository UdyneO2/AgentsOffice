// Renderer Markdown kecil untuk laporan Sweeper. Semua teks di-escape dulu, jadi aman dari HTML/skrip sisipan.
(function (root) {
  function esc(s) {
    return s
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function inline(s) {
    s = esc(s);
    s = s.replace(/`([^`]+)`/g, "<code>$1</code>");
    s = s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    s = s.replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>");
    s = s.replace(
      /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g,
      '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>'
    );
    return s;
  }

  function render(md) {
    var lines = String(md).replace(/\r\n?/g, "\n").split("\n");
    var html = "";
    var list = null;
    var para = [];
    var inCode = false;
    var codeBuf = [];

    function flushPara() {
      if (para.length) {
        html += "<p>" + inline(para.join(" ")) + "</p>";
        para = [];
      }
    }
    function flushList() {
      if (list) {
        html += "</" + list + ">";
        list = null;
      }
    }

    for (var i = 0; i < lines.length; i++) {
      var line = lines[i];
      var m;

      if (/^\s*```/.test(line)) {
        if (inCode) {
          html += "<pre><code>" + esc(codeBuf.join("\n")) + "</code></pre>";
          codeBuf = [];
          inCode = false;
        } else {
          flushPara();
          flushList();
          inCode = true;
        }
        continue;
      }
      if (inCode) {
        codeBuf.push(line);
        continue;
      }

      if ((m = line.match(/^(#{1,6})\s+(.*)$/))) {
        flushPara();
        flushList();
        html += "<h" + m[1].length + ">" + inline(m[2]) + "</h" + m[1].length + ">";
      } else if ((m = line.match(/^\s*[-*]\s+(.*)$/))) {
        flushPara();
        if (list !== "ul") {
          flushList();
          html += "<ul>";
          list = "ul";
        }
        html += "<li>" + inline(m[1]) + "</li>";
      } else if ((m = line.match(/^\s*\d+[.)]\s+(.*)$/))) {
        flushPara();
        if (list !== "ol") {
          flushList();
          html += "<ol>";
          list = "ol";
        }
        html += "<li>" + inline(m[1]) + "</li>";
      } else if (/^\s*>\s?/.test(line)) {
        flushPara();
        flushList();
        html += "<blockquote>" + inline(line.replace(/^\s*>\s?/, "")) + "</blockquote>";
      } else if (/^\s*(---|\*\*\*)\s*$/.test(line)) {
        flushPara();
        flushList();
        html += "<hr>";
      } else if (line.trim() === "") {
        flushPara();
        flushList();
      } else {
        flushList();
        para.push(line.trim());
      }
    }

    if (inCode) html += "<pre><code>" + esc(codeBuf.join("\n")) + "</code></pre>";
    flushPara();
    flushList();
    return html;
  }

  function titleOf(md) {
    var m = String(md).match(/^#\s+(.+)$/m);
    return m ? m[1].trim() : "";
  }

  var api = { render: render, titleOf: titleOf, esc: esc };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  else root.SweeperMd = api;
})(typeof window !== "undefined" ? window : this);
