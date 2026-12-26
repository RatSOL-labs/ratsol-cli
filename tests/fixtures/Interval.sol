// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

// Three contracts that differ only in their constructor. Interval.spec has the invariant
// `low <= high`, which `raise` keeps in each of them.

contract Interval {
    uint256 low;
    uint256 high;

    constructor(uint256 low_, uint256 high_) {
        require(low_ <= high_);
        low = low_;
        high = high_;
    }

    function raise(uint256 x) external {
        if (x > high) high = x;
    }
}

// The constructor does not compare its arguments, so a deployment can break the invariant.
contract IntervalUnchecked {
    uint256 low;
    uint256 high;

    constructor(uint256 low_, uint256 high_) {
        low = low_;
        high = high_;
    }

    function raise(uint256 x) external {
        if (x > high) high = x;
    }
}

// The deployment establishes the invariant, but the constructor has a parameter that is not of a
// value type.
contract IntervalNamed {
    uint256 low;
    uint256 high;

    constructor(string memory name) {
        high = bytes(name).length;
    }

    function raise(uint256 x) external {
        if (x > high) high = x;
    }
}
