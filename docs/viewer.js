(function () {
  var drop = document.getElementById("drop");
  var picker = document.getElementById("picker");
  var paste = document.getElementById("paste");
  var show = document.getElementById("show");
  var output = document.getElementById("output");
  var actions = document.getElementById("actions");
  var printBtn = document.getElementById("print");
  var clearBtn = document.getElementById("clear");
  var status = document.getElementById("status");

  function display(text, name) {
    output.innerHTML = SweeperMd.render(text);
    actions.hidden = false;
    var title = SweeperMd.titleOf(text) || name || "Laporan";
    document.title = title + " - Sweeper";
    status.textContent = name ? "Dibuka: " + name : "";
    output.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  function readFile(file) {
    if (!file) return;
    if (file.size > 2 * 1024 * 1024) {
      status.textContent = "File terlalu besar (maks 2 MB).";
      return;
    }
    var reader = new FileReader();
    reader.onload = function () { display(String(reader.result), file.name); };
    reader.onerror = function () { status.textContent = "Gagal membaca file."; };
    reader.readAsText(file, "utf-8");
  }

  picker.addEventListener("change", function () { readFile(picker.files[0]); });

  ["dragenter", "dragover"].forEach(function (ev) {
    drop.addEventListener(ev, function (e) { e.preventDefault(); drop.classList.add("over"); });
  });
  ["dragleave", "drop"].forEach(function (ev) {
    drop.addEventListener(ev, function (e) { e.preventDefault(); drop.classList.remove("over"); });
  });
  drop.addEventListener("drop", function (e) {
    readFile(e.dataTransfer && e.dataTransfer.files[0]);
  });

  show.addEventListener("click", function () {
    if (paste.value.trim()) display(paste.value, "");
    else status.textContent = "Tempel isi laporan dulu.";
  });

  printBtn.addEventListener("click", function () { window.print(); });
  clearBtn.addEventListener("click", function () {
    output.innerHTML = "";
    paste.value = "";
    picker.value = "";
    actions.hidden = true;
    status.textContent = "";
    document.title = "Viewer laporan - Sweeper";
  });
})();
