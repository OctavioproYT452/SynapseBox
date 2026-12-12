# Versión 2.34.0

- **Documentos: el archivo real se genera al dejar de editar.** Mientras editas, el panel autoguarda cada pocos segundos y antes cada guardado lanzaba una conversión con LibreOffice (CPU y RAM sin necesidad). Ahora el archivo (docx, xlsx, pptx…) se genera cuando pasan 20 s sin guardados y, si se edita sin parar, como mucho cada 3 minutos. Al crear, duplicar o importar sale enseguida. Exportar siempre da lo último: si el archivo aún no está al día, se convierte en ese momento.
- **Guardados seguros:** un guardado a la vez por documento (antes dos seguidos podían pisarse, p. ej. con el historial de versiones). El candado se libera al terminar.
- **Se libera todo al terminar:** sin cachés en memoria (2.33.0); además, los restos de conversiones interrumpidas en la carpeta temporal se borran al arrancar y cada hora.
- La API no cambia.
