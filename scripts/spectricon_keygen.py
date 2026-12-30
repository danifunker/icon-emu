#!/usr/bin/env python3
"""Convenience wrapper: `spectricon_keygen.py ...` == `spectricon_license.py keygen ...`."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from spectricon_license import main

if __name__ == "__main__":
    sys.argv.insert(1, "keygen")
    main()
