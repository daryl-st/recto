package com.ryuk.recto.ui

import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith

/*
 * The one way Recto changes what is shown: pages, tabs, periods and filters.
 * A short crossfade, the same length everywhere. Richer motion belongs to the
 * look backs alone.
 */

/** How long a change of page, tab, period or filter takes. */
const val SWITCH_MILLIS = 180

fun <T> switchSpec(): FiniteAnimationSpec<T> = tween(SWITCH_MILLIS)

/**
 * For pages that cover what is behind them: the new one fades in over the
 * old, which stays until it is covered, so nothing behind shows through.
 * [isLeaving] fades the page out instead, to show what was under it.
 */
fun over(isLeaving: Boolean = false): ContentTransform =
    if (isLeaving) EnterTransition.None togetherWith fadeOut(switchSpec())
    // A tween of no length counts as done at once, whatever its delay: snap waits.
    else fadeIn(switchSpec()) togetherWith fadeOut(snap(delayMillis = SWITCH_MILLIS))

/** For content on the same paper, such as one month and the next: both fade at once. */
fun <T> AnimatedContentTransitionScope<T>.across(): ContentTransform =
    (fadeIn(switchSpec()) togetherWith fadeOut(switchSpec())) using SizeTransform(clip = false) { _, _ -> switchSpec() }
