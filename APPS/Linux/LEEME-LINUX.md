# SynapseBox para Linux

Cliente de escritorio (GTK 4, escrito en Rust) para tu servidor SynapseBox 2.23 o superior: inicio de sesión y registro, espacio usado, **sincronización de una carpeta** y actualizaciones propias. Se distribuye como **código fuente** (`.tar.gz`): cada PC lo compila para sí mismo con las optimizaciones de su procesador (`-C target-cpu=native`, LTO), así que arranca rápido y consume poco.

## Instalar

**Instalador automático (recomendado):** `synapsebox-installer.sh` detecta tu distribución (Debian/Ubuntu/Mint, Fedora/RHEL, Arch/Manjaro, openSUSE, Alpine, Void), instala lo que falte (compilador, GTK 4, git, curl; y Node.js si lo aceptas) pidiendo tu contraseña de `sudo` solo si hace falta, instala Rust con rustup para tu usuario, **clona** el repositorio, **compila** la app para tu procesador y la **instala** con su icono en el menú y el comando `sbox`.

```bash
bash synapsebox-installer.sh                 # para tu usuario (~/.local)
bash synapsebox-installer.sh -y --service    # sin preguntas y con sincronización en segundo plano
curl -fsSL https://raw.githubusercontent.com/OctavioproYT452/SynapseBox/HEAD/APPS/Linux/synapsebox-installer.sh | bash   # sin descargar nada antes
```

Opciones: `-y/--yes`, `--service`, `--with-node`, `--prefix DIR`, `--local` (compila el código que está junto al script, sin clonar), `--no-launch`. Para que el comando de una línea funcione, sube `synapsebox-installer.sh` a `APPS/Linux/` del repositorio.

**A mano:** instala las dependencias (`build-essential pkg-config libgtk-4-dev` en Debian/Ubuntu; `gcc pkgconf-pkg-config gtk4-devel` en Fedora; `base-devel gtk4` en Arch), Rust ≥ 1.80 (<https://rustup.rs>) y ejecuta `./install.sh` (para tu usuario, sin sudo). Abre **SynapseBox** desde el menú de aplicaciones.

## Usar

- **Iniciar sesión:** escribe la dirección del servidor (`https://nube.ejemplo.com`, `192.168.1.20:3001` o un enlace de ngrok), usuario y contraseña. Si el servidor tiene el registro abierto aparece **Crear una**; al registrarte se muestran los códigos de recuperación (solo una vez). La sesión se guarda como token en `~/.config/synapsebox/config.json` (permisos 0600).
- **Sincronización:** elige la carpeta del PC y (opcional) la carpeta de SynapseBox. Opciones: dirección (bidireccional, solo subir, solo bajar); estrategia (copiar todo lo actual y luego los cambios · solo copiar lo actual una vez y detenerse · solo los cambios desde ahora); y por separado archivos nuevos, modificados, borrados y carpetas. La copia inicial nunca borra; lo borrado en el PC por la sincronización va a `.sync-trash` (30 días) y lo borrado en el servidor, a su papelera. Los conflictos se guardan como `nombre (conflicto fecha).ext`.
- **Con servidor 2.25 o superior** usa además subida reanudable con comprobación SHA-256 (archivos de más de 8 MB), renombrados sin volver a copiar, borrado por lotes y descargas reanudables. Con uno anterior sigue funcionando sin esas ventajas.
- **Segundo plano:** con la ventana abierta sincroniza cada X minutos. Para que siga con la ventana cerrada, pulsa **Activar servicio** (Sincronización) o instala con `./install.sh --service`; es un servicio de usuario de systemd (`systemctl --user status synapsebox-sync`).
- Sin interfaz: `synapsebox-linux --sync-once`, `--daemon`, `--check-update`, `--update`, `--version` (y todo lo de la sección siguiente con `sbox`).

## Terminal: el comando `sbox`

`./install.sh` crea `~/.local/bin/sbox` (enlace al mismo programa) y el autocompletado de bash. Todo lo que hace la interfaz y más se puede hacer sin ella, con los mismos ajustes y la misma sesión:
```bash
sbox login -s https://nube.ejemplo.com -u ana      # pide la contraseña sin mostrarla (--password-stdin para scripts; --code para 2FA)
sbox status                                        # sesión, servidor, espacio y sincronización (--json disponible)
sbox ls Documentos -l                              # lista una carpeta del servidor
sbox upload foto.jpg informe.pdf -d Trabajo        # sube (sin destino: «Subidas del PC»; nunca pisa archivos salvo --overwrite)
sbox download Trabajo/informe.pdf -o ~/Descargas   # baja un archivo o una carpeta entera
sbox mkdir Trabajo/2026 ; sbox mv a.txt Trabajo ; sbox rm viejo.txt -y ; sbox share Trabajo/informe.pdf --days 7
sbox sync folder ~/Nube Documentos ; sbox sync on ; sbox sync now      # sincronización de carpeta
sbox config list ; sbox config set mode upload ; sbox config set interval 30
sbox service on                                    # sincroniza en segundo plano (systemd de usuario)
sbox sessions ; sbox passwd ; sbox trash ; sbox search informe ; sbox update install ; sbox gui
```
`sbox help` muestra todas las órdenes. Sin servidor 2.25 o superior, `mv` solo mueve a una carpeta existente o renombra dentro de la misma carpeta.

## Actualizar

La app mira la carpeta **`APPS/Linux/dist`** de la rama `main` de `OctavioproYT452/SynapseBox`, elige el `SynapseBox-vX.Y.Z.tar.gz` de versión más alta y, si es mayor que la instalada, avisa con una notificación (una vez al día; se puede desactivar). En **Actualizaciones** → *Descargar, compilar e instalar* la app descarga el paquete, lo compila en tu PC y se reinstala donde estaba (si es una instalación del sistema en `/usr/local`, te da el comando con `sudo`). También: `sbox update install` (o `sbox update check` para solo mirar). Después, cierra y vuelve a abrir la app.

## Publicar una versión nueva (para ti)

1. Sube la versión en `Cargo.toml`.
2. `./make-release.sh` crea `dist/SynapseBox-vX.Y.Z.tar.gz`.
3. Súbelo a `APPS/Linux/dist/` en GitHub (rama `main`). Con eso las apps instaladas lo detectan.

## Desinstalar

`./uninstall.sh` (añade `--purge` para borrar también ajustes y estado; tus archivos no se tocan).

## Novedades 1.8.0
- Hojas: las fórmulas se reajustan solas al insertar o borrar filas y columnas (las celdas borradas dan #REF!).
- Hojas: Rellenar abajo / derecha (ajusta referencias relativas y respeta `$`), Serie numérica y Buscar / Reemplazar todo.
- Documentos: buscador en la lista, Duplicar, y en el editor Historial de versiones (restaurar) y Duplicar. Las versiones y duplicar necesitan servidor 2.32.0.

## Novedades 1.7.1

- Corregido el error de compilación de la sección Documentos (`confirm` no era accesible).
- **Actualizaciones mucho más rápidas:** la carpeta de compilación ahora se conserva en `~/.cache/synapsebox/build`, así que solo la primera actualización compila las librerías de Rust; las siguientes compilan únicamente la app. Además, `install.sh` intenta compilar primero **sin red** (con las librerías ya guardadas en la caché de cargo) y solo descarga si falta alguna. Si compilas a mano, puedes usar `SB_TARGET_DIR=ruta ./install.sh` para lo mismo.

## Novedades 1.7.0

Paridad con Android 1.12.0, Windows 1.6.0 y el editor web 2.31. Nueva página **Documentos** (y mosaico en Inicio); necesita servidor 2.30+ con LibreOffice:
- **Texto:** editor con marcas (`**negrita**`, `*cursiva*`, `__subrayado__`, `# títulos`, listas, citas, alineación) y **vista previa con formato** al lado; buscar y reemplazar todo.
- **Hoja de cálculo:** cuadrícula con barra de fórmulas, formato de celda (negrita, cursiva, subrayado, alineación, relleno y color), 22 funciones, rangos con Mayús+clic, copiar/cortar/pegar, deshacer/rehacer, ordenar, autosuma e insertar/eliminar filas y columnas. Atajos: flechas, Supr, Intro, Ctrl+C/X/V/Z/Y/B/I/U.
- **Presentaciones:** 10 temas y 4 diseños (portada, contenido, dos columnas, sección), miniaturas, duplicar/mover/eliminar y **modo presentación** a pantalla completa (flechas/espacio, Esc para salir).
- **Autoguardado cada 30 s**; exportar y descargar a `Descargas/` (docx, odt, pdf, xlsx, ods, csv, pptx, odp…) o guardar una copia en el servidor; abrir archivos existentes de tu carpeta.
- Dependencia nueva `cairo-rs` (ya la usa GTK4; se descarga al compilar).
- Limitaciones: el editor de texto no conserva tablas ni imágenes (avisa; edítalo en el navegador); las fórmulas no se reajustan al insertar filas o columnas.

## Novedades 1.6.0

Paridad con la app de Android 1.10.0. Nueva página **Herramientas** (y cuatro mosaicos en Inicio) con:
- **Papelera:** ver, restaurar, eliminar para siempre o vaciar la papelera del servidor.
- **Enlaces:** lista con caducidad, contraseña y descargas hechas/límite; copiar, abrir, editar caducidad y límite, reiniciar contador, revocar y crear enlaces nuevos (límite y edición: servidor 2.29).
- **Almacenamiento:** reparto por tipo, carpetas que más pesan y archivos antiguos.
- **Notas** del servidor: crear, editar, fijar, buscar, copiar y eliminar (servidor 2.29).
- **Actividad de la cuenta:** accesos correctos y fallidos con IP y dispositivo (servidor 2.29).
- En `sbox`: `shares`, `share --max`, `stats`, `notes`, `logins` y `trash delete`.

## Novedades 1.5.0

- **Instalador automático `synapsebox-installer.sh`:** detecta tu SO, instala dependencias (sudo solo si hace falta), clona, compila e instala, con una interfaz de terminal en los colores de la app de Android.

## Novedades 1.4.0

- **Nuevo diseño, igual que Android y en tema oscuro por defecto:** fondo oscuro, tarjetas redondeadas con título en color de acento, barra lateral renovada, botones redondeados y **mosaicos de acción** en Inicio (Subir, Sincronizar, Explorar, Panel web).
- **Explorar (nuevo):** página para buscar por nombre y filtrar tus archivos por *Recientes*, *Imágenes*, *Vídeos*, *Audio*, *Documentos*, *Comprimidos* o *Carpetas vacías*; cada resultado se puede ver, descargar o copiar su ruta. Terminal: `sbox recent`, `sbox type <images|video|audio|docs|archives>`, `sbox empty-folders` (con `-l` y `--json`). `type` y `empty-folders` necesitan servidor 2.26 o superior.

## Novedades 1.3.0

- **Instalar el servidor en este equipo:** en la pantalla de inicio de sesión, apartado «¿No tienes un servidor?»: abre una terminal y ejecuta el instalador oficial de SynapseBox (`get.sh`: instala git y Node.js si faltan, pide tu contraseña de administrador en esa terminal y arranca el servidor). Después, «Usar este equipo como servidor» rellena `http://localhost:3001`. También por terminal: `sbox install-server [-y] [--no-start]`.

## Novedades 1.2.0

- **Archivos de usuarios (solo administradores):** página nueva en la ventana (la opción solo aparece si tu cuenta es admin) y comandos `sbox admin users | ls <usuario> [ruta] [-l] | get <usuario> <ruta> [-o destino] | rm <usuario> <ruta>… [-y]`. Permite ver, descargar y eliminar (a la papelera de ese usuario) los archivos y carpetas de cualquier cuenta; **no crea, modifica ni renombra**. Usa `/api/admin/files`, `/api/admin/file` y `/api/admin/delete-file`, que el servidor solo permite a administradores. Las carpetas no se descargan enteras.

## Novedades 1.1.1

- Las actualizaciones se buscan ahora en `APPS/Linux/dist/` (antes `APPS/Linux/`). Las versiones anteriores siguen mirando la carpeta antigua: instala esta una vez a mano.

## Novedades 1.1.0

- Los emojis de la interfaz se sustituyeron por iconos SVG simbólicos (se recolorean con el tema claro/oscuro; van dentro del programa y se registran en `~/.cache/synapsebox/icons`).
- Nuevo comando `sbox` con todas las funciones (cuenta, ajustes, sincronización, archivos, sesiones, servicio, actualizaciones).
- Nuevo botón **Subir archivos…** en Inicio (a la carpeta «Subidas del PC», sin pisar archivos existentes).
- El resumen de la sincronización usa palabras en vez de símbolos («3 subidos · 2 bajados · 0 borrados»).

## Notas

- La interfaz es de escritorio con barra lateral; no incluye icono en la bandeja del sistema (GTK 4 no lo ofrece): para seguir sincronizando con la ventana cerrada usa el servicio.
- No se ha podido compilar en el entorno donde se escribió: si `./install.sh` muestra errores, cópialos tal cual para corregirlos.
