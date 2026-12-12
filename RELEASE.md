# Versión 2.32.0

- **Historial de versiones de los documentos:** el editor guarda una copia del contenido anterior (como mucho una cada 10 minutos, las 20 últimas) y se puede **ver y restaurar** cualquiera. Al restaurar, lo que había no se pierde: pasa a ser otra versión.
- **Duplicar documento** y **búsqueda por nombre / filtro por tipo** en la lista (`?q=` y `?kind=`).
- **Optimización:** la lista de documentos se guarda en memoria (antes se leían todos los JSON, que pueden pesar varios MB, en cada consulta, al renombrar o al crear uno) y las **conversiones de LibreOffice se guardan en caché**: exportar otra vez el mismo contenido, o descargar justo después de que se generara el archivo al autoguardar, es instantáneo; dos peticiones iguales a la vez comparten una sola conversión.
- **API:** nivel 7, funcionalidad `doc-versions`. Detalles en el README.
