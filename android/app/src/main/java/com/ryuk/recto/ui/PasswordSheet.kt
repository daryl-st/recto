package com.ryuk.recto.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp

/** Asks for the password of a locked PDF. Null means the reader gave up. */
@Composable
fun PasswordSheet(locked: Locked, onDone: (String?) -> Unit) {
    var text by remember(locked) { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    LaunchedEffect(locked) { focus.requestFocus() }
    val open = { if (text.isNotEmpty()) onDone(text) }
    BottomSheet({ onDone(null) }, spacing = Arrangement.spacedBy(12.dp)) {
        Words("This file is locked", Type.title, Modifier.semantics { heading() })
        Words(
            if (locked.wrong) "That password didn't open it. Try again." else "Type its password to open it. Recto keeps the password on this phone only, so it won't ask again.",
            Type.small, color = if (locked.wrong) palette.accent else palette.muted,
        )
        val shape = RoundedCornerShape(12.dp)
        BasicTextField(
            text, { text = it },
            Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = "Password" },
            textStyle = Type.body.copy(color = palette.ink),
            cursorBrush = SolidColor(palette.accent),
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Go, autoCorrectEnabled = false),
            keyboardActions = KeyboardActions(onGo = { open() }),
            singleLine = true,
        ) { field ->
            Box(Modifier.fillMaxWidth().clip(shape).background(palette.paper).border(1.dp, palette.line, shape).padding(16.dp)) {
                if (text.isEmpty()) Words("Password", Type.body, color = palette.muted)
                field()
            }
        }
        TextButton("Open", Modifier.align(Alignment.End)) { open() }
    }
}
