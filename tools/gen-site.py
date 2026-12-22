# Erzeugt website/index.template.html aus website/page.tpl (Aufruf im Projektordner: python3 tools/gen-site.py).
def b(de,en,tag='span',cls=''):
    c=f' class="{cls}"' if cls else ''
    return f'<{tag}{c} data-l="de">{de}</{tag}><{tag}{c} data-l="en">{en}</{tag}>'
def imgm(theme,name,alt_de,alt_en):
    # beide Themes und Sprachen; CSS blendet nach html[data-theme]/lang ein
    out=''
    for th in ('dunkel','hell'):
        out+=('<img data-l="de" data-t="%s" src="img/%s-%s.png" alt="%s" loading="lazy">'%(th,th,name,alt_de)
             +'<img data-l="en" data-t="%s" src="img/en-%s-%s.png" alt="%s" loading="lazy">'%(th,th,name,alt_en))
    return out
gallery=[
("haupt","Zwei Panels","Two panes","Tabs, Pfadleiste, Laufwerke und Favoriten – und alles per Tastatur: F5 kopiert, F6 verschiebt, F8 löscht in den Papierkorb.","Tabs, breadcrumbs, drives and favourites – and everything by keyboard: F5 copies, F6 moves, F8 deletes to the trash."),
("sync","Synchronisieren","Synchronise","Zwei Ordner abgleichen wie mit FreeFileSync: erst Vorschau, dann ausführen. Mit Ausschluss-Vorlagen wie Rusts <code>target/</code>.","Compare two folders like FreeFileSync: preview first, then run. With exclude presets such as Rust’s <code>target/</code>."),
("konvertieren","Konvertieren","Convert","M4A zu MP3, PNG zu WebP, MKV zu MP4 – Format und Qualität wählen, Originale behalten oder in den Papierkorb.","M4A to MP3, PNG to WebP, MKV to MP4 – pick format and quality, keep the originals or send them to the trash."),
("betrachter","Betrachter","Viewer","F3 zeigt Markdown formatiert (Taste M wechselt zum Quelltext), Code mit Syntax-Farben, Bilder und mehr.","F3 shows Markdown rendered (key M switches to source), code with syntax colours, images and more."),
("darstellung","Dein Look","Your look","Wähle den Stil von KDE Plasma, GNOME oder Windows 11 – oder den klassischen Commander. Hell, dunkel, Akzentfarbe, Deutsch und Englisch.","Pick the style of KDE Plasma, GNOME or Windows 11 – or the classic commander. Light, dark, accent colour, English and German."),
]
ON=' class="on"'
tabs=''.join('<button data-tab="%d"%s>%s</button>'%(i,ON if i==0 else '',b(d,e)) for i,(n,d,e,dd,ee) in enumerate(gallery))
panels=''.join('<figure class="shotp" data-panel="%d"%s><div class="win">%s</div><figcaption>%s</figcaption></figure>\n'%(i,'' if i==0 else ' hidden',imgm('dunkel',n,d,e),b(dd,ee)) for i,(n,d,e,dd,ee) in enumerate(gallery))
feat=[
("💾","Backup, ohne Altlasten zurückzuholen","Back up without resurrecting old files","Ordner auf den Stick oder das NAS spiegeln: Nur Neues wird kopiert, Gelöschtes kommt nicht zurück – und du siehst vorher genau, was passiert.","Mirror folders to a stick or NAS: only new files are copied, deleted files do not come back – and you see exactly what will happen first."),
("🎵","100 Dateien umwandeln, ein Klick","Convert 100 files with one click","M4A nach MP3, PNG nach WebP, MKV nach MP4. Format und Qualität wählen, Originale behalten oder in den Papierkorb.","M4A to MP3, PNG to WebP, MKV to MP4. Pick format and quality, keep the originals or send them to the trash."),
("⌨️","Alles mit der Tastatur","Everything from the keyboard","F5 kopiert, F6 verschiebt, F8 löscht in den Papierkorb. Wer die Maus mag, bedient dieselben Funktionen per Klick.","F5 copies, F6 moves, F8 deletes to the trash. If you prefer the mouse, the same functions are one click away."),
("🌐","Server wie ein Ordner","Servers like a folder","SFTP, SMB, FTP und WebDAV öffnen sich wie lokale Ordner. Verbindungen werden gemerkt – ohne Passwort zu speichern.","SFTP, SMB, FTP and WebDAV open like local folders. Connections are remembered – without storing passwords."),
("📖","Lesen, ohne zu öffnen","Read without opening","F3 zeigt Markdown formatiert, Code mit Syntax-Farben, Bilder und Texte – sofort, ohne ein weiteres Programm.","F3 shows Markdown rendered, code with syntax colours, images and text – instantly, without another program."),
("🧰","Auch unterwegs dabei","Takes you anywhere","Die USB-Version läuft ohne Installation, und Einstellungen bleiben auf dem Stick. Auf dem fremden Rechner bleibt nichts zurück.","The USB version runs without installation and keeps its settings on the stick. Nothing is left on a foreign computer."),
]
cards=''.join('<div class="card"><div class="ic">%s</div><h3>%s</h3><p>%s</p></div>\n'%(i,b(d,e),b(dd,ee)) for i,d,e,dd,ee in feat)
switch=[
("Dateien kopieren (Strg+C / Strg+V)","Copy files (Ctrl+C / Ctrl+V)","<kbd>F5</kbd> – Ziel ist einfach das andere Panel","<kbd>F5</kbd> – the target is simply the other pane"),
("Umbenennen (F2)","Rename (F2)","<kbd>F2</kbd> – bei vielen Dateien mit Vorschau (<kbd>Strg+M</kbd>)","<kbd>F2</kbd> – with a preview for many files (<kbd>Ctrl+M</kbd>)"),
("C:\\ D:\\ E:\\","C:\\ D:\\ E:\\","<kbd>Alt+F1</kbd> / <kbd>Alt+F2</kbd> – Laufwerke, USB, Netzwerk","<kbd>Alt+F1</kbd> / <kbd>Alt+F2</kbd> – drives, USB, network"),
("Papierkorb","Recycle Bin","<kbd>F8</kbd> – landet im Papierkorb, wiederherstellbar","<kbd>F8</kbd> – goes to the trash, restorable"),
("robocopy / FreeFileSync","robocopy / FreeFileSync","<kbd>Alt+S</kbd> – Ordner vergleichen und synchronisieren","<kbd>Alt+S</kbd> – compare and synchronise folders"),
("7-Zip / WinRAR","7-Zip / WinRAR","<kbd>Alt+F5</kbd> packen, <kbd>Alt+F9</kbd> entpacken (ZIP, TAR.GZ)","<kbd>Alt+F5</kbd> pack, <kbd>Alt+F9</kbd> extract (ZIP, TAR.GZ)"),
("Eingabeaufforderung hier öffnen","Open command prompt here","<kbd>Alt+T</kbd> – Terminal im aktuellen Ordner","<kbd>Alt+T</kbd> – terminal in the current folder"),
("Netzlaufwerk verbinden","Map network drive","<kbd>Strg+N</kbd> – SFTP, SMB, FTP, WebDAV, Verbindungen merken","<kbd>Ctrl+N</kbd> – SFTP, SMB, FTP, WebDAV, saved connections"),
]
sw=''.join('<tr><td>%s</td><td>%s</td></tr>\n'%(b(d,e),b(dd,ee)) for d,e,dd,ee in switch)
V="@VERSION@"
dl=[
("AppImage","AppImage","rcommander-%s-x86_64.AppImage"%V,"Läuft auf jeder Distribution – herunterladen, ausführbar machen, starten.","Runs on any distribution – download, make executable, run.",None),
("Debian / Ubuntu / Mint (.deb)","Debian / Ubuntu / Mint (.deb)","rcommander_%s_amd64.deb"%V,"","","sudo apt install ./rcommander_%s_amd64.deb"%V),
("Fedora / openSUSE (.rpm)","Fedora / openSUSE (.rpm)","rcommander-%s-1.x86_64.rpm"%V,"","","sudo dnf install ./rcommander-%s-1.x86_64.rpm"%V),
("Arch / Manjaro (AUR)","Arch / Manjaro (AUR)",None,"Aus dem AUR bauen:","Build from the AUR:","yay -S rcommander"),
("Flatpak","Flatpak","rcommander-%s.flatpak"%V,"","","flatpak install --user rcommander-%s.flatpak"%V),
("USB-Version (portabel)","USB version (portable)","rcommander-%s-x86_64-usb-portable.tar.gz"%V,"Auf den Stick entpacken, <code>RCommander.sh</code> starten. Einstellungen bleiben auf dem Stick.","Unpack onto the stick and run <code>RCommander.sh</code>. Settings stay on the stick.",None),
]
def tile(de,en,fde,fen,f,cmd):
    link='<a href="downloads/%s">%s</a>'%(f,f) if f else ''
    c='<pre>%s</pre>'%cmd if cmd else ''
    return '<div class="dist"><h3>%s</h3><p>%s</p>%s%s</div>\n'%(b(de,en),b(fde,fen),link,c)
rows=''
rows+=tile("Ubuntu · Debian · Mint","Ubuntu · Debian · Mint","Paket (.deb)","Package (.deb)",dl[1][2],dl[1][5])
rows+=tile("Fedora · openSUSE","Fedora · openSUSE","Paket (.rpm)","Package (.rpm)",dl[2][2],dl[2][5])
rows+=tile("Arch · Manjaro","Arch · Manjaro","Aus dem AUR","From the AUR",None,dl[3][5])
rows+=tile("Jede Distribution","Any distribution","AppImage – herunterladen, ausführbar machen, starten","AppImage – download, make executable, run",dl[0][2],"chmod +x rcommander-%s-x86_64.AppImage"%V)
rows+=tile("Flatpak","Flatpak","Sandbox-Paket","Sandboxed package",dl[4][2],dl[4][5])
rows+=tile("USB-Stick (portabel)","USB stick (portable)","Entpacken und RCommander.sh starten","Unpack and run RCommander.sh",dl[5][2],None)
SUMS='<a href="downloads/SHA256SUMS">SHA256SUMS</a>'
tpl=open('website/page.tpl').read()
rep={'@TABS@':tabs,'@PANELS@':panels,'@CARDS@':cards,'@SWITCH@':sw,'@ROWS@':rows,'@SRC@':'rcommander-%s-src.tar.gz'%V,
 '@SUMS_SUB@':b("Für Linux mit Wayland (KDE Plasma, GNOME, …). Prüfsummen: "+SUMS+".","For Linux with Wayland (KDE Plasma, GNOME, …). Checksums: "+SUMS+"."),
 '@HERO@':imgm('','haupt','RCommander mit zwei Panels','RCommander with two panes')}
for k,v in rep.items(): tpl=tpl.replace(k,v)
import re
def bb(m): return b(m.group(1),m.group(2))
tpl=re.sub(r'\{\{(.*?)\|\|(.*?)\}\}',bb,tpl,flags=re.S)
open('website/index.template.html','w').write(tpl)
