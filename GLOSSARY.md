# Glosario

**Entrada del pty**:
Todo lo que Void envía al programa que corre en la terminal en nombre del usuario: comandos, teclas, texto, pegados, archivos soltados e interrupciones. No incluye las respuestas automáticas de la terminal ni el ratón.
_Evitar_: input del shell, stdin, bytes al shell

**Bloque**:
Un comando ejecutado junto con su salida, que Void muestra como una unidad dentro del panel.
_Evitar_: celda, entrada de historial

**Pegado protegido**:
Modo en que el programa pide recibir el texto pegado marcado como pegado (bracketed paste), para distinguirlo de lo tecleado.
_Evitar_: paste seguro, modo pegado

**Ciclo de vida del comando**:
Lo que le pasa a un comando desde que empieza hasta que termina: si sigue activo, si te necesita y si su bloque queda guardado o no deja rastro.
_Evitar_: estado del shell, fase del proceso

**Pestaña activa**:
La pestaña que se ve y recibe el teclado. Cerrar otra pestaña no la cambia.
_Evitar_: pestaña seleccionada, pestaña actual

**Comando de inicio**:
El comando que levanta una pestaña de un workspace; se guarda en la pestaña y «Levantar» lo vuelve a ejecutar.
_Evitar_: comando de arranque, script de la pestaña

**Origen del comando**:
Quién pidió ejecutar un comando: el usuario, ctl, «Levantar», un selector de la statusline o Void mismo. Decide si el comando queda en el historial y si pasa a ser el comando de inicio.
_Evitar_: fuente del comando, disparador

**Autocompletado**:
Tab completa comandos, carpetas y archivos de la palabra bajo el cursor del prompt.
_Evitar_: autocompletar, sugerencias

**Formulario flotante**:
Ventana pequeña con un solo campo para renombrar una pestaña o un workspace, o para fijar el comando de inicio.
_Evitar_: diálogo, modal

**Copia de rescate**:
Lo que Void guarda cuando un archivo de configuración, sesión o historial está dañado, antes de abrir con valores por defecto.
_Evitar_: backup, archivo de respaldo
