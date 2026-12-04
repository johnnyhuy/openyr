# Skirmish Credits slider limits

The 1280x800 fallback compositor frames use an authored map credit
profile with limits 5000 and 9530 and step 100. They show the starting
minimum, the exact maximum after the right-edge track click, and the
minimum restored by dragging the thumb left.

The baseline recording shows the old 9500 result on the same track click.
The fixed regression exercises both drag directions, thumb grabs and
interior rounding, using aligned and unaligned ranges and a step wider than
the interval at three frame sizes. The fixture uses the native pointer
handlers and contains no retail art, running simulation or live desktop
events.
