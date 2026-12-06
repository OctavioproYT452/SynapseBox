# Versión 2.30.0

- **Editor de documentos con LibreOffice** (solo si el servidor lo tiene instalado): nuevo panel **Documentos** (`/office.html`) para crear y editar documentos de texto, hojas de cálculo con fórmulas y presentaciones.
- **Autoguardado cada 30 s** en la carpeta **Documentos** del usuario: el contenido editable y el archivo real (docx, xlsx, pptx u otro formato a elegir) generado con LibreOffice. Cuenta en la cuota.
- **Exportación** a todos los formatos de LibreOffice para cada tipo (odt, docx, doc, rtf, txt, html, pdf, epub / ods, xlsx, xls, csv / odp, pptx, ppt, png, jpg, svg), descargando o guardando una copia en Documentos.
- **Abrir archivos existentes** (docx, odt, rtf, txt, html, xlsx, ods, csv) y **convertir** cualquier documento de tu carpeta con `/api/office/convert`.
- **Seguridad:** el HTML se limpia antes de convertir (sin scripts ni recursos externos) y todo se hace con la cuenta del usuario y su cuota.
- **API para apps:** `api` sube a 6, `/api/session` incluye `office` y `/api/client/info` anuncia `documents`.
- **README:** sección «Editor de documentos con LibreOffice» y las rutas nuevas.
