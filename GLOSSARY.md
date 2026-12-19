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
