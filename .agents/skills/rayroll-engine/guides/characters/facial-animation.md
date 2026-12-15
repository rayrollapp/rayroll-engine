# Facial animation and expression
Use for a blink, lip sync, mouth shape, eyes, gaze, eyebrows, smiling, talking or emotional reactions.

Choose one readable change per beat. Aim the eyes just before the head turns. Let a brow anticipate recognition and let the mouth follow. Offset blinks across characters, keeping important contacts visible. For a neutral face, hold the gaze between changes. Tie mouth poses to supplied syllable times when sync matters.

Build the eyes and mouth in the same local box as the face. Choose all surface and feature colors from the brief. Move the pupils together for gaze. For a blink centered on time `b`, shrink the eye height `h` with `smoothstep(0,.095,abs(time-b))`, keeping the upper edge at `centerY-h/2`. Drive the mouth morph with a 0–1 smile track. In an exchange, time the second smile after contact.

For a drawn SVG, isolate lids, iris, brows and mouth with stable IDs. Move pupils within the visible whites. Use matching commands and control-point counts for each mouth morph. Add further independent offsets with `morph.also`. Each weighted delta starts at the original path. If shapes overextend at combined weights, reduce the overlapping offsets. Use a pose layer for head inclination and `attach` the facial group once so features stay registered. Mesh pins are useful for cheek deformation across one continuous SVG path.
