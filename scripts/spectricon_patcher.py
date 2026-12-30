#!/usr/bin/env python3
"""Convenience wrapper: `spectricon_patcher.py ...` == `spectricon_license.py patch ...`."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from spectricon_license import main

if __name__ == "__main__":
    sys.argv.insert(1, "patch")
    main()
