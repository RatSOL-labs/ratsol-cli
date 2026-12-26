// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

import {Owned} from "@helpers/Owned.sol";

// Inheritance is outside the supported subset.
contract Store is Owned {
    uint256 public price;
}

// Has no specification.
contract Free {
    uint256 public total;
}
